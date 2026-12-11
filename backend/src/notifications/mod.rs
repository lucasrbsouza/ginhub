//! Notification management: preferences, deduplication, persistence and
//! queueing for delivery. Notifications are always stored *before* any
//! external delivery is attempted, so a failed push never loses an event.

// Dynamic SQL in this module joins only constant fragments and `?` placeholders; values are always bound.
use chrono::{Duration, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::Row;

use crate::core::time::{self, now, now_str};
use crate::core::{NotificationCategory, Priority, ToolId};
use crate::database::{Db, get_setting, set_setting};
use crate::events::HubEvent;
use crate::state::AppState;

pub mod messages;

pub const PREFS_KEY: &str = "notification_prefs";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CategoryPrefs {
    /// Store and show in the center.
    pub enabled: bool,
    /// Also deliver as a system (Web Push) notification.
    pub push: bool,
}

impl Default for CategoryPrefs {
    fn default() -> Self {
        CategoryPrefs { enabled: true, push: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct QuietHours {
    pub enabled: bool,
    /// "HH:MM" in the user's local time.
    pub start: String,
    pub end: String,
}

impl Default for QuietHours {
    fn default() -> Self {
        QuietHours { enabled: false, start: "22:00".into(), end: "07:00".into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationPrefs {
    pub enabled: bool,
    pub categories: std::collections::BTreeMap<String, CategoryPrefs>,
    /// Minimum priority sent as a system notification.
    pub push_min_priority: Priority,
    pub muted_tools: Vec<ToolId>,
    pub muted_integrations: Vec<String>,
    pub snooze_until: Option<String>,
    pub quiet_hours: QuietHours,
    /// Browser's UTC offset in minutes (sent by the frontend) for quiet hours.
    pub utc_offset_minutes: i32,
    pub max_push_per_hour: u32,
    pub dedup_window_hours: u32,
    pub retention_days: u32,
    pub push_language: String,
}

impl Default for NotificationPrefs {
    fn default() -> Self {
        let mut categories = std::collections::BTreeMap::new();
        for c in NotificationCategory::ALL {
            let push = !matches!(c, NotificationCategory::General);
            categories.insert(c.as_str().to_string(), CategoryPrefs { enabled: true, push });
        }
        NotificationPrefs {
            enabled: true,
            categories,
            push_min_priority: Priority::Medium,
            muted_tools: vec![],
            muted_integrations: vec![],
            snooze_until: None,
            quiet_hours: QuietHours::default(),
            utc_offset_minutes: 0,
            max_push_per_hour: 10,
            dedup_window_hours: 24,
            retention_days: 90,
            push_language: "pt-BR".into(),
        }
    }
}

impl NotificationPrefs {
    pub fn category(&self, c: NotificationCategory) -> CategoryPrefs {
        self.categories.get(c.as_str()).cloned().unwrap_or_default()
    }

    fn minutes(hhmm: &str) -> Option<i32> {
        let (h, m) = hhmm.split_once(':')?;
        Some(h.parse::<i32>().ok()? * 60 + m.parse::<i32>().ok()?)
    }

    /// Whether `at` (UTC) falls inside the configured quiet hours.
    pub fn in_quiet_hours(&self, at: chrono::DateTime<chrono::Utc>) -> bool {
        if !self.quiet_hours.enabled {
            return false;
        }
        let (Some(start), Some(end)) = (Self::minutes(&self.quiet_hours.start), Self::minutes(&self.quiet_hours.end)) else {
            return false;
        };
        let local = at + Duration::minutes(self.utc_offset_minutes as i64);
        let m = (local.hour() * 60 + local.minute()) as i32;
        if start <= end { m >= start && m < end } else { m >= start || m < end }
    }

    pub fn snoozed(&self, at: chrono::DateTime<chrono::Utc>) -> bool {
        self.snooze_until.as_deref().and_then(time::parse).is_some_and(|until| at < until)
    }
}

pub async fn load_prefs(db: &Db) -> NotificationPrefs {
    get_setting::<NotificationPrefs>(db, PREFS_KEY).await.ok().flatten().unwrap_or_default()
}

pub async fn save_prefs(db: &Db, prefs: &NotificationPrefs) -> sqlx::Result<()> {
    set_setting(db, PREFS_KEY, prefs).await
}

/// Action offered by a notification. Never destructive by itself: it only
/// navigates to a screen where the user can act.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Action {
    /// view_update | view_tool | view_integration | view_operation | open_url | review_conflicts | view_project | view_settings
    pub kind: String,
    /// In-app route, e.g. `/integrations/<id>`.
    pub route: Option<String>,
    /// External URL (official instructions, advisory).
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct NewNotification {
    pub event_type: String,
    pub category: Option<NotificationCategory>,
    pub priority: Option<Priority>,
    pub dedup_key: String,
    pub params: Value,
    pub tool: Option<ToolId>,
    pub integration_id: Option<String>,
    pub installation_id: Option<String>,
    pub project_id: Option<String>,
    pub source_label: Option<String>,
    pub source_url: Option<String>,
    pub action: Option<Action>,
    /// State-based event: notify once per dedup key, ever (the key encodes
    /// the state, e.g. the new version). Repeated detections are ignored
    /// instead of re-surfacing after the dedup window.
    pub persistent: bool,
}

impl NewNotification {
    pub fn new(event_type: &str, category: NotificationCategory, priority: Priority, dedup_key: impl Into<String>) -> Self {
        NewNotification {
            event_type: event_type.into(),
            category: Some(category),
            priority: Some(priority),
            dedup_key: dedup_key.into(),
            params: json!({}),
            ..Default::default()
        }
    }

    pub fn params(mut self, params: Value) -> Self {
        self.params = params;
        self
    }

    pub fn tool(mut self, tool: ToolId) -> Self {
        self.tool = Some(tool);
        self
    }

    pub fn integration(mut self, id: Option<String>) -> Self {
        self.integration_id = id;
        self
    }

    pub fn installation(mut self, id: Option<String>) -> Self {
        self.installation_id = id;
        self
    }

    pub fn project(mut self, id: Option<String>) -> Self {
        self.project_id = id;
        self
    }

    pub fn source(mut self, label: impl Into<String>, url: Option<String>) -> Self {
        self.source_label = Some(label.into());
        self.source_url = url;
        self
    }

    pub fn persistent(mut self) -> Self {
        self.persistent = true;
        self
    }

    pub fn action(mut self, kind: &str, route: Option<String>, url: Option<String>) -> Self {
        self.action = Some(Action { kind: kind.into(), route, url });
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmitOutcome {
    Created,
    Deduplicated,
    Suppressed,
}

/// Persists a notification (deduplicated) and queues push deliveries.
pub async fn emit(state: &AppState, n: NewNotification) -> anyhow::Result<(EmitOutcome, Option<String>)> {
    let prefs = load_prefs(&state.db).await;
    let category = n.category.unwrap_or(NotificationCategory::General);
    let priority = n.priority.unwrap_or(Priority::Low);
    let cat_prefs = prefs.category(category);
    if !prefs.enabled || !cat_prefs.enabled {
        return Ok((EmitOutcome::Suppressed, None));
    }
    if n.tool.is_some_and(|t| prefs.muted_tools.contains(&t)) {
        return Ok((EmitOutcome::Suppressed, None));
    }
    if n.integration_id.as_ref().is_some_and(|i| prefs.muted_integrations.contains(i)) {
        return Ok((EmitOutcome::Suppressed, None));
    }
    let now_t = now();
    let ts = time::to_str(now_t);
    let window_start = time::to_str(now_t - Duration::hours(prefs.dedup_window_hours.max(1) as i64));

    if n.persistent {
        let seen: Option<String> = sqlx::query_scalar("SELECT id FROM notifications WHERE dedup_key = ? LIMIT 1")
            .bind(&n.dedup_key)
            .fetch_optional(&state.db)
            .await?;
        if seen.is_some() {
            return Ok((EmitOutcome::Deduplicated, seen));
        }
    }

    // Deduplicate: same key within the window and not dismissed.
    let existing = sqlx::query(
        "SELECT id FROM notifications WHERE dedup_key = ? AND dismissed_at IS NULL AND (created_at >= ? OR read_at IS NULL)
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(&n.dedup_key)
    .bind(&window_start)
    .fetch_optional(&state.db)
    .await?;
    if let Some(row) = existing {
        let id: String = row.get(0);
        sqlx::query("UPDATE notifications SET occurrences = occurrences + 1, last_occurred_at = ?, params = ? WHERE id = ?")
            .bind(&ts)
            .bind(n.params.to_string())
            .bind(&id)
            .execute(&state.db)
            .await?;
        if let Some(dto) = get(&state.db, &id).await? {
            state.events.publish(HubEvent::Notification { notification: dto, new: false });
        }
        return Ok((EmitOutcome::Deduplicated, Some(id)));
    }

    let id = uuid::Uuid::now_v7().to_string();
    let expires = time::to_str(now_t + Duration::days(prefs.retention_days.max(1) as i64));

    // Decide on push delivery.
    let mut push = cat_prefs.push && priority.rank() >= prefs.push_min_priority.rank();
    if push && priority != Priority::Critical && (prefs.snoozed(now_t) || prefs.in_quiet_hours(now_t)) {
        push = false;
    }
    if push {
        let hour_ago = time::to_str(now_t - Duration::hours(1));
        // Counts pushes actually queued for a browser, so a burst of events
        // before any browser subscribed does not hold back later pushes.
        let recent: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT d.notification_id) FROM notification_deliveries d
             JOIN notifications n ON n.id = d.notification_id
             WHERE d.created_at >= ? AND n.event_type != 'test'",
        )
        .bind(&hour_ago)
        .fetch_one(&state.db)
        .await?;
        if recent >= prefs.max_push_per_hour as i64 && priority != Priority::Critical {
            push = false;
        }
    }

    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO notifications (id, dedup_key, category, priority, event_type, params, tool, integration_id, installation_id,
            project_id, source_label, source_url, action, push_eligible, occurrences, created_at, last_occurred_at, expires_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&n.dedup_key)
    .bind(category.as_str())
    .bind(priority.as_str())
    .bind(&n.event_type)
    .bind(n.params.to_string())
    .bind(n.tool.map(|t| t.as_str()))
    .bind(&n.integration_id)
    .bind(&n.installation_id)
    .bind(&n.project_id)
    .bind(&n.source_label)
    .bind(&n.source_url)
    .bind(n.action.as_ref().map(|a| serde_json::to_string(a).unwrap_or_default()))
    .bind(push as i64)
    .bind(&ts)
    .bind(&ts)
    .bind(&expires)
    .execute(&mut *tx)
    .await?;
    if push {
        sqlx::query(
            "INSERT INTO notification_deliveries (id, notification_id, subscription_id, status, attempts, next_attempt_at, created_at)
             SELECT lower(hex(randomblob(16))), ?, id, 'pending', 0, ?, ? FROM push_subscriptions WHERE enabled = 1",
        )
        .bind(&id)
        .bind(&ts)
        .bind(&ts)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    tracing::info!(event = %n.event_type, %id, push, "notification created");
    if let Some(dto) = get(&state.db, &id).await? {
        state.events.publish(HubEvent::Notification { notification: dto, new: true });
    }
    if push {
        state.delivery_wake.notify_one();
    }
    Ok((EmitOutcome::Created, Some(id)))
}

/// Convenience wrapper that logs instead of failing the caller.
pub async fn emit_logged(state: &AppState, n: NewNotification) {
    let event = n.event_type.clone();
    if let Err(e) = emit(state, n).await {
        tracing::error!(event, error = %e, "failed to store notification");
    }
}

const SELECT: &str = "SELECT n.id, n.dedup_key, n.category, n.priority, n.event_type, n.params, n.tool, n.integration_id,
    n.installation_id, n.project_id, n.source_label, n.source_url, n.action, n.push_eligible, n.occurrences, n.created_at,
    n.last_occurred_at, n.read_at, n.archived_at, n.dismissed_at, n.expires_at,
    (SELECT name FROM integrations i WHERE i.id = n.integration_id) AS integration_name,
    (SELECT name FROM projects p WHERE p.id = n.project_id) AS project_name,
    (SELECT COUNT(*) FROM notification_deliveries d WHERE d.notification_id = n.id AND d.status = 'sent') AS sent,
    (SELECT COUNT(*) FROM notification_deliveries d WHERE d.notification_id = n.id AND d.status IN ('failed','expired')) AS failed,
    (SELECT COUNT(*) FROM notification_deliveries d WHERE d.notification_id = n.id AND d.status = 'pending') AS pending
    FROM notifications n";

fn row_to_dto(r: &sqlx::sqlite::SqliteRow) -> Value {
    let parse = |s: Option<String>| s.and_then(|v| serde_json::from_str::<Value>(&v).ok()).unwrap_or(Value::Null);
    json!({
        "id": r.get::<String, _>("id"),
        "dedup_key": r.get::<String, _>("dedup_key"),
        "category": r.get::<String, _>("category"),
        "priority": r.get::<String, _>("priority"),
        "event_type": r.get::<String, _>("event_type"),
        "params": parse(r.get("params")),
        "tool": r.get::<Option<String>, _>("tool"),
        "integration_id": r.get::<Option<String>, _>("integration_id"),
        "integration_name": r.get::<Option<String>, _>("integration_name"),
        "installation_id": r.get::<Option<String>, _>("installation_id"),
        "project_id": r.get::<Option<String>, _>("project_id"),
        "project_name": r.get::<Option<String>, _>("project_name"),
        "source_label": r.get::<Option<String>, _>("source_label"),
        "source_url": r.get::<Option<String>, _>("source_url"),
        "action": parse(r.get("action")),
        "push_eligible": r.get::<i64, _>("push_eligible") == 1,
        "occurrences": r.get::<i64, _>("occurrences"),
        "created_at": r.get::<String, _>("created_at"),
        "last_occurred_at": r.get::<String, _>("last_occurred_at"),
        "read_at": r.get::<Option<String>, _>("read_at"),
        "archived_at": r.get::<Option<String>, _>("archived_at"),
        "dismissed_at": r.get::<Option<String>, _>("dismissed_at"),
        "expires_at": r.get::<Option<String>, _>("expires_at"),
        "delivery": {
            "sent": r.get::<i64, _>("sent"),
            "failed": r.get::<i64, _>("failed"),
            "pending": r.get::<i64, _>("pending"),
        }
    })
}

pub async fn get(db: &Db, id: &str) -> sqlx::Result<Option<Value>> {
    let row = sqlx::query(AssertSqlSafe(format!("{SELECT} WHERE n.id = ?"))).bind(id).fetch_optional(db).await?;
    Ok(row.as_ref().map(row_to_dto))
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct ListQuery {
    /// unread | read | archived | all (default: active = not archived/dismissed)
    pub status: Option<String>,
    pub category: Option<String>,
    pub priority: Option<String>,
    pub tool: Option<String>,
    /// Exact event type, e.g. `integration_update_available`.
    pub event_type: Option<String>,
    pub q: Option<String>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

pub async fn list(db: &Db, q: &ListQuery) -> sqlx::Result<(Vec<Value>, i64)> {
    let mut where_ = vec!["n.dismissed_at IS NULL".to_string()];
    let mut binds: Vec<String> = Vec::new();
    match q.status.as_deref() {
        Some("unread") => where_.push("n.read_at IS NULL AND n.archived_at IS NULL".into()),
        Some("read") => where_.push("n.read_at IS NOT NULL AND n.archived_at IS NULL".into()),
        Some("archived") => where_.push("n.archived_at IS NOT NULL".into()),
        Some("all") => {}
        _ => where_.push("n.archived_at IS NULL".into()),
    }
    for (col, val) in [("n.category", &q.category), ("n.priority", &q.priority), ("n.tool", &q.tool), ("n.event_type", &q.event_type)] {
        if let Some(v) = val.as_ref().filter(|v| !v.is_empty()) {
            where_.push(format!("{col} = ?"));
            binds.push(v.clone());
        }
    }
    if let Some(text) = q.q.as_ref().filter(|v| !v.trim().is_empty()) {
        where_.push(
            "(n.params LIKE ? OR n.event_type LIKE ? OR n.source_label LIKE ? OR EXISTS (SELECT 1 FROM integrations i WHERE i.id = n.integration_id AND i.name LIKE ?))".into(),
        );
        let like = format!("%{}%", text.trim());
        for _ in 0..4 {
            binds.push(like.clone());
        }
    }
    let where_sql = where_.join(" AND ");
    let page_size = q.page_size.unwrap_or(30).clamp(1, 200) as i64;
    let page = q.page.unwrap_or(1).max(1) as i64;

    let count_sql = format!("SELECT COUNT(*) FROM notifications n WHERE {where_sql}");
    let mut count_q = sqlx::query_scalar::<_, i64>(AssertSqlSafe(count_sql));
    for b in &binds {
        count_q = count_q.bind(b);
    }
    let total = count_q.fetch_one(db).await?;

    let sql = format!("{SELECT} WHERE {where_sql} ORDER BY n.last_occurred_at DESC LIMIT ? OFFSET ?");
    let mut query = sqlx::query(AssertSqlSafe(sql));
    for b in &binds {
        query = query.bind(b);
    }
    let rows = query.bind(page_size).bind((page - 1) * page_size).fetch_all(db).await?;
    Ok((rows.iter().map(row_to_dto).collect(), total))
}

pub async fn counts(db: &Db) -> sqlx::Result<Value> {
    let unread: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM notifications WHERE read_at IS NULL AND archived_at IS NULL AND dismissed_at IS NULL")
            .fetch_one(db)
            .await?;
    let rows = sqlx::query(
        "SELECT priority, COUNT(*) FROM notifications WHERE read_at IS NULL AND archived_at IS NULL AND dismissed_at IS NULL GROUP BY priority",
    )
    .fetch_all(db)
    .await?;
    let mut by_priority = serde_json::Map::new();
    for r in rows {
        by_priority.insert(r.get::<String, _>(0), json!(r.get::<i64, _>(1)));
    }
    Ok(json!({ "unread": unread, "by_priority": by_priority }))
}

/// Applies a state change: read | unread | archive | unarchive | dismiss.
pub async fn set_state(state: &AppState, id: &str, action: &str) -> anyhow::Result<bool> {
    let ts = now_str();
    let sql = match action {
        "read" => "UPDATE notifications SET read_at = COALESCE(read_at, ?) WHERE id = ?",
        "unread" => "UPDATE notifications SET read_at = NULL WHERE id = ? AND ? IS NOT NULL",
        "archive" => "UPDATE notifications SET archived_at = ?, read_at = COALESCE(read_at, archived_at) WHERE id = ?",
        "unarchive" => "UPDATE notifications SET archived_at = NULL WHERE id = ? AND ? IS NOT NULL",
        "dismiss" => "UPDATE notifications SET dismissed_at = ?, read_at = COALESCE(read_at, dismissed_at) WHERE id = ?",
        _ => anyhow::bail!("unknown action {action}"),
    };
    let result = if action == "unread" || action == "unarchive" {
        sqlx::query(sql).bind(id).bind(&ts).execute(&state.db).await?
    } else {
        sqlx::query(sql).bind(&ts).bind(id).execute(&state.db).await?
    };
    if result.rows_affected() > 0 {
        state.events.publish(HubEvent::NotificationsChanged);
    }
    Ok(result.rows_affected() > 0)
}

pub async fn mark_all_read(state: &AppState) -> sqlx::Result<u64> {
    let r = sqlx::query("UPDATE notifications SET read_at = ? WHERE read_at IS NULL AND dismissed_at IS NULL")
        .bind(now_str())
        .execute(&state.db)
        .await?;
    state.events.publish(HubEvent::NotificationsChanged);
    Ok(r.rows_affected())
}

/// Deletes expired notifications (and their deliveries via cascade).
pub async fn purge_expired(db: &Db) -> sqlx::Result<u64> {
    let r = sqlx::query("DELETE FROM notifications WHERE expires_at IS NOT NULL AND expires_at < ?").bind(now_str()).execute(db).await?;
    Ok(r.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn quiet_hours_wrap_midnight() {
        let mut p = NotificationPrefs {
            quiet_hours: QuietHours { enabled: true, start: "22:00".into(), end: "07:00".into() },
            utc_offset_minutes: -180, // UTC-3
            ..Default::default()
        };
        let at = |h| chrono::Utc.with_ymd_and_hms(2026, 1, 1, h, 0, 0).unwrap();
        assert!(p.in_quiet_hours(at(2)), "23:00 local");
        assert!(p.in_quiet_hours(at(9)), "06:00 local");
        assert!(!p.in_quiet_hours(at(13)), "10:00 local");
        p.quiet_hours.enabled = false;
        assert!(!p.in_quiet_hours(at(2)));
    }

    #[test]
    fn default_prefs_cover_all_categories() {
        let p = NotificationPrefs::default();
        for c in NotificationCategory::ALL {
            assert!(p.categories.contains_key(c.as_str()));
        }
        assert!(p.category(NotificationCategory::Security).push);
        assert!(!p.category(NotificationCategory::General).push);
    }
}
