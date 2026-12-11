//! Delivery of stored notifications to subscribed browsers via Web Push.
//!
//! The queue lives in `notification_deliveries`: one row per
//! (notification, subscription). Rows survive restarts, are retried with
//! exponential backoff and expire when the event is too old to matter. A
//! failed push never removes the notification from the in-app center.

use std::sync::OnceLock;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use futures::StreamExt;
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::Row;

use crate::core::time::{self, now, now_str};
use crate::notifications::{self, messages};
use crate::state::AppState;

pub mod webpush;

use webpush::{PushMessage, SendOutcome};

/// Give up on a delivery after this many attempts.
pub const MAX_ATTEMPTS: i64 = 8;
/// Do not deliver pushes for events older than this.
pub const MAX_AGE_HOURS: i64 = 24;
/// Disable a subscription after this many consecutive failures.
pub const MAX_SUBSCRIPTION_FAILURES: i64 = 20;

fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(10))
            // Never follow redirects from push services (SSRF hardening).
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("GinHub/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("push http client")
    })
}

pub fn backoff(attempts: i64) -> chrono::Duration {
    let secs = 30i64.saturating_mul(1i64 << attempts.clamp(0, 10));
    chrono::Duration::seconds(secs.min(6 * 3600))
}

#[derive(Debug, Clone, Serialize)]
pub struct Subscription {
    pub id: String,
    pub endpoint_host: String,
    pub label: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: String,
    pub last_success_at: Option<String>,
    pub last_failure_at: Option<String>,
    pub failure_count: i64,
    pub enabled: bool,
}

fn validate_key(value: &str, expected_len: usize, what: &str) -> anyhow::Result<()> {
    let bytes = B64.decode(value.trim_end_matches('=')).map_err(|_| anyhow::anyhow!("{what} is not base64url"))?;
    if bytes.len() != expected_len {
        anyhow::bail!("{what} must be {expected_len} bytes");
    }
    Ok(())
}

/// Stores (or refreshes) a browser subscription. Returns its id.
pub async fn subscribe(
    state: &AppState,
    endpoint: &str,
    p256dh: &str,
    auth: &str,
    label: Option<&str>,
    user_agent: Option<&str>,
) -> anyhow::Result<String> {
    webpush::validate_endpoint(endpoint, state.config.push_allow_any_host, state.config.push_allow_insecure)?;
    validate_key(p256dh, 65, "p256dh")?;
    validate_key(auth, 16, "auth")?;
    let label = label.map(|l| crate::sources::registry::truncate(l.trim(), 80)).filter(|l| !l.is_empty());
    let ua = user_agent.map(|u| crate::sources::registry::truncate(u, 300));
    let id = uuid::Uuid::now_v7().to_string();
    let row = sqlx::query(
        "INSERT INTO push_subscriptions (id, endpoint, p256dh, auth, label, user_agent, created_at, enabled)
         VALUES (?, ?, ?, ?, ?, ?, ?, 1)
         ON CONFLICT(endpoint) DO UPDATE SET p256dh = excluded.p256dh, auth = excluded.auth,
            label = COALESCE(excluded.label, push_subscriptions.label), user_agent = excluded.user_agent,
            enabled = 1, failure_count = 0
         RETURNING id",
    )
    .bind(&id)
    .bind(endpoint)
    .bind(p256dh)
    .bind(auth)
    .bind(label)
    .bind(ua)
    .bind(now_str())
    .fetch_one(&state.db)
    .await?;
    Ok(row.get(0))
}

pub async fn list_subscriptions(state: &AppState) -> sqlx::Result<Vec<Subscription>> {
    let rows = sqlx::query(
        "SELECT id, endpoint, label, user_agent, created_at, last_success_at, last_failure_at, failure_count, enabled
         FROM push_subscriptions ORDER BY created_at",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| Subscription {
            id: r.get("id"),
            endpoint_host: crate::sources::http::host_of(&r.get::<String, _>("endpoint")),
            label: r.get("label"),
            user_agent: r.get("user_agent"),
            created_at: r.get("created_at"),
            last_success_at: r.get("last_success_at"),
            last_failure_at: r.get("last_failure_at"),
            failure_count: r.get("failure_count"),
            enabled: r.get::<i64, _>("enabled") == 1,
        })
        .collect())
}

/// Looks a subscription up by endpoint (used by the browser to know whether
/// it is registered).
pub async fn find_by_endpoint(state: &AppState, endpoint: &str) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT id FROM push_subscriptions WHERE endpoint = ?").bind(endpoint).fetch_optional(&state.db).await
}

pub async fn delete_subscription(state: &AppState, id: &str) -> sqlx::Result<bool> {
    let r = sqlx::query("DELETE FROM push_subscriptions WHERE id = ?").bind(id).execute(&state.db).await?;
    Ok(r.rows_affected() > 0)
}

pub async fn update_subscription(state: &AppState, id: &str, label: Option<&str>, enabled: Option<bool>) -> sqlx::Result<bool> {
    let r = sqlx::query(
        "UPDATE push_subscriptions SET label = COALESCE(?, label), enabled = COALESCE(?, enabled),
            failure_count = CASE WHEN ? = 1 THEN 0 ELSE failure_count END WHERE id = ?",
    )
    .bind(label.map(|l| crate::sources::registry::truncate(l.trim(), 80)))
    .bind(enabled.map(|e| e as i64))
    .bind(enabled.map(|e| e as i64))
    .bind(id)
    .execute(&state.db)
    .await?;
    Ok(r.rows_affected() > 0)
}

/// Stores a "test" notification and queues it for one subscription (or all).
pub async fn send_test(state: &AppState, subscription_id: Option<&str>) -> anyhow::Result<String> {
    let id = uuid::Uuid::now_v7().to_string();
    let ts = now_str();
    let expires = time::to_str(now() + chrono::Duration::days(7));
    let mut tx = state.db.begin().await?;
    sqlx::query(
        "INSERT INTO notifications (id, dedup_key, category, priority, event_type, params, push_eligible, occurrences,
            created_at, last_occurred_at, expires_at, source_label, action)
         VALUES (?, ?, 'system', 'low', 'test', '{}', 1, 1, ?, ?, ?, 'GinHub', ?)",
    )
    .bind(&id)
    .bind(format!("test:{id}"))
    .bind(&ts)
    .bind(&ts)
    .bind(&expires)
    .bind(json!({"kind": "view_settings", "route": "/settings#notifications"}).to_string())
    .execute(&mut *tx)
    .await?;
    let q = if subscription_id.is_some() {
        "INSERT INTO notification_deliveries (id, notification_id, subscription_id, status, attempts, next_attempt_at, created_at)
         SELECT lower(hex(randomblob(16))), ?, id, 'pending', 0, ?, ? FROM push_subscriptions WHERE id = ?"
    } else {
        "INSERT INTO notification_deliveries (id, notification_id, subscription_id, status, attempts, next_attempt_at, created_at)
         SELECT lower(hex(randomblob(16))), ?, id, 'pending', 0, ?, ? FROM push_subscriptions WHERE enabled = 1 AND ? IS NULL"
    };
    let inserted = sqlx::query(q).bind(&id).bind(&ts).bind(&ts).bind(subscription_id).execute(&mut *tx).await?.rows_affected();
    tx.commit().await?;
    if inserted == 0 {
        anyhow::bail!("no matching push subscription");
    }
    state.delivery_wake.notify_one();
    if let Some(dto) = notifications::get(&state.db, &id).await? {
        state.events.publish(crate::events::HubEvent::Notification { notification: dto, new: true });
    }
    Ok(id)
}

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct DeliveryStats {
    pub sent: u32,
    pub retried: u32,
    pub failed: u32,
    pub expired: u32,
    pub gone: u32,
}

struct Due {
    id: String,
    subscription_id: String,
    attempts: i64,
    endpoint: String,
    p256dh: String,
    auth: String,
    payload: Vec<u8>,
    urgency: &'static str,
    topic: String,
}

fn urgency(priority: &str) -> &'static str {
    match priority {
        "critical" => "high",
        "high" | "medium" => "normal",
        _ => "low",
    }
}

/// Builds the JSON payload read by the service worker (`public/sw.js`).
pub fn payload(row: &sqlx::sqlite::SqliteRow, lang: &str) -> Value {
    let params: Value = serde_json::from_str(&row.get::<String, _>("params")).unwrap_or(json!({}));
    let event_type: String = row.get("event_type");
    let mut p = params.clone();
    if let (Some(obj), Some(tool)) = (p.as_object_mut(), row.get::<Option<String>, _>("tool")) {
        obj.entry("tool").or_insert(Value::String(tool));
    }
    if let (Some(obj), Some(name)) = (p.as_object_mut(), row.get::<Option<String>, _>("integration_name")) {
        obj.entry("name").or_insert(Value::String(name));
    }
    let (title, body) = messages::render(&event_type, &p, lang);
    let notification_id: String = row.get("nid");
    let action: Option<Value> = row.get::<Option<String>, _>("action").and_then(|a| serde_json::from_str(&a).ok());
    let route = action
        .as_ref()
        .and_then(|a| a.get("route"))
        .and_then(Value::as_str)
        .map(String::from)
        .unwrap_or_else(|| format!("/notifications?id={notification_id}"));
    let sep = if route.contains('?') { '&' } else { '?' };
    json!({
        "v": 1,
        "id": notification_id,
        "title": title,
        "body": body,
        "tag": row.get::<String, _>("dedup_key"),
        "url": format!("{route}{sep}from=push&nid={notification_id}"),
        "priority": row.get::<String, _>("priority"),
        "category": row.get::<String, _>("category"),
        "created_at": row.get::<String, _>("created_at"),
        "lang": lang,
    })
}

/// Sends every due delivery once. Returns what happened.
pub async fn deliver_due(state: &AppState) -> anyhow::Result<DeliveryStats> {
    let mut stats = DeliveryStats::default();
    let now_t = now();
    let ts = time::to_str(now_t);
    let cutoff = time::to_str(now_t - chrono::Duration::hours(MAX_AGE_HOURS));

    // Expire stale or orphaned rows.
    stats.expired += sqlx::query(
        "UPDATE notification_deliveries SET status = 'expired', last_error = COALESCE(last_error, 'event too old')
         WHERE status = 'pending' AND notification_id IN (SELECT id FROM notifications WHERE created_at < ? OR dismissed_at IS NOT NULL)",
    )
    .bind(&cutoff)
    .execute(&state.db)
    .await?
    .rows_affected() as u32;
    sqlx::query(
        "UPDATE notification_deliveries SET status = 'skipped', last_error = 'subscription disabled'
         WHERE status = 'pending' AND subscription_id IN (SELECT id FROM push_subscriptions WHERE enabled = 0)",
    )
    .execute(&state.db)
    .await?;

    let lang = notifications::load_prefs(&state.db).await.push_language;
    let rows = sqlx::query(
        "SELECT d.id AS did, d.subscription_id, d.attempts, s.endpoint, s.p256dh, s.auth,
                n.id AS nid, n.dedup_key, n.category, n.priority, n.event_type, n.params, n.tool, n.action, n.created_at,
                (SELECT name FROM integrations i WHERE i.id = n.integration_id) AS integration_name
         FROM notification_deliveries d
         JOIN notifications n ON n.id = d.notification_id
         JOIN push_subscriptions s ON s.id = d.subscription_id
         WHERE d.status = 'pending' AND d.next_attempt_at <= ? AND s.enabled = 1
         ORDER BY d.next_attempt_at LIMIT 50",
    )
    .bind(&ts)
    .fetch_all(&state.db)
    .await?;

    let due: Vec<Due> = rows
        .iter()
        .map(|r| {
            let body = payload(r, &lang);
            Due {
                id: r.get("did"),
                subscription_id: r.get("subscription_id"),
                attempts: r.get("attempts"),
                endpoint: r.get("endpoint"),
                p256dh: r.get("p256dh"),
                auth: r.get("auth"),
                payload: serde_json::to_vec(&body).unwrap_or_default(),
                urgency: urgency(&r.get::<String, _>("priority")),
                topic: webpush::topic_for(&r.get::<String, _>("dedup_key")),
            }
        })
        .collect();

    let subject = state.config.vapid_subject.clone();
    let results: Vec<(Due, SendOutcome)> = futures::stream::iter(due)
        .map(|d| {
            let subject = subject.clone();
            async move {
                let outcome = webpush::send(
                    client(),
                    &state.vapid,
                    &subject,
                    PushMessage {
                        endpoint: &d.endpoint,
                        p256dh: &d.p256dh,
                        auth: &d.auth,
                        payload: &d.payload,
                        ttl_secs: 24 * 3600,
                        urgency: d.urgency,
                        topic: Some(d.topic.clone()),
                    },
                )
                .await;
                (d, outcome)
            }
        })
        .buffer_unordered(4)
        .collect()
        .await;

    for (d, outcome) in results {
        let ts = now_str();
        match outcome {
            SendOutcome::Sent => {
                stats.sent += 1;
                sqlx::query("UPDATE notification_deliveries SET status = 'sent', attempts = attempts + 1, sent_at = ?, last_error = NULL WHERE id = ?")
                    .bind(&ts)
                    .bind(&d.id)
                    .execute(&state.db)
                    .await?;
                sqlx::query("UPDATE push_subscriptions SET last_success_at = ?, failure_count = 0 WHERE id = ?")
                    .bind(&ts)
                    .bind(&d.subscription_id)
                    .execute(&state.db)
                    .await?;
            }
            SendOutcome::Gone => {
                stats.gone += 1;
                tracing::info!(subscription = %d.subscription_id, "push subscription expired; disabling it");
                sqlx::query("UPDATE notification_deliveries SET status = 'failed', attempts = attempts + 1, last_error = 'subscription expired (404/410)' WHERE id = ?")
                    .bind(&d.id)
                    .execute(&state.db)
                    .await?;
                sqlx::query(
                    "UPDATE push_subscriptions SET enabled = 0, last_failure_at = ?, failure_count = failure_count + 1 WHERE id = ?",
                )
                .bind(&ts)
                .bind(&d.subscription_id)
                .execute(&state.db)
                .await?;
            }
            SendOutcome::Retry(err) | SendOutcome::Failed(err) if d.attempts + 1 >= MAX_ATTEMPTS => {
                stats.failed += 1;
                record_failure(state, &d, &err, true).await?;
            }
            SendOutcome::Retry(err) => {
                stats.retried += 1;
                record_failure(state, &d, &err, false).await?;
            }
            SendOutcome::Failed(err) => {
                stats.failed += 1;
                record_failure(state, &d, &err, true).await?;
            }
        }
    }
    if stats != DeliveryStats::default() {
        tracing::info!(?stats, "push delivery pass");
        state.events.publish(crate::events::HubEvent::NotificationsChanged);
    }
    Ok(stats)
}

async fn record_failure(state: &AppState, d: &Due, err: &str, permanent: bool) -> anyhow::Result<()> {
    let ts = now_str();
    let next = time::to_str(now() + backoff(d.attempts));
    tracing::warn!(delivery = %d.id, attempts = d.attempts + 1, permanent, error = %err, "push delivery failed");
    sqlx::query("UPDATE notification_deliveries SET status = ?, attempts = attempts + 1, last_error = ?, next_attempt_at = ? WHERE id = ?")
        .bind(if permanent { "failed" } else { "pending" })
        .bind(crate::sources::registry::truncate(err, 500))
        .bind(next)
        .bind(&d.id)
        .execute(&state.db)
        .await?;
    sqlx::query(
        "UPDATE push_subscriptions SET last_failure_at = ?, failure_count = failure_count + 1,
            enabled = CASE WHEN failure_count + 1 >= ? THEN 0 ELSE enabled END WHERE id = ?",
    )
    .bind(&ts)
    .bind(MAX_SUBSCRIPTION_FAILURES)
    .bind(&d.subscription_id)
    .execute(&state.db)
    .await?;
    Ok(())
}

/// Manually re-queues failed deliveries of one notification ("resend").
pub async fn requeue(state: &AppState, notification_id: &str) -> sqlx::Result<u64> {
    let ts = now_str();
    let r = sqlx::query(
        "UPDATE notification_deliveries SET status = 'pending', attempts = 0, next_attempt_at = ?, last_error = NULL
         WHERE notification_id = ? AND status IN ('failed', 'expired', 'skipped')
           AND subscription_id IN (SELECT id FROM push_subscriptions WHERE enabled = 1)",
    )
    .bind(&ts)
    .bind(notification_id)
    .execute(&state.db)
    .await?;
    // Subscriptions added after the notification was created get a row too.
    let r2 = sqlx::query(
        "INSERT OR IGNORE INTO notification_deliveries (id, notification_id, subscription_id, status, attempts, next_attempt_at, created_at)
         SELECT lower(hex(randomblob(16))), ?, id, 'pending', 0, ?, ? FROM push_subscriptions WHERE enabled = 1",
    )
    .bind(notification_id)
    .bind(&ts)
    .bind(&ts)
    .execute(&state.db)
    .await?;
    sqlx::query("UPDATE notifications SET push_eligible = 1, created_at = created_at WHERE id = ?")
        .bind(notification_id)
        .execute(&state.db)
        .await?;
    state.delivery_wake.notify_one();
    Ok(r.rows_affected() + r2.rows_affected())
}

/// Long-running delivery loop: wakes on new notifications or every 30 s.
pub async fn run(state: AppState, mut shutdown: tokio::sync::watch::Receiver<bool>) {
    tracing::info!("push delivery loop started");
    loop {
        if let Err(e) = deliver_due(&state).await {
            tracing::error!(error = %e, "push delivery pass failed");
        }
        state.heartbeats.lock().await.insert("push_delivery".into(), chrono::Utc::now());
        tokio::select! {
            _ = state.delivery_wake.notified() => {}
            _ = tokio::time::sleep(Duration::from_secs(30)) => {}
            _ = shutdown.changed() => {
                tracing::info!("push delivery loop stopped");
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_caps() {
        assert_eq!(backoff(0).num_seconds(), 30);
        assert_eq!(backoff(1).num_seconds(), 60);
        assert_eq!(backoff(3).num_seconds(), 240);
        assert_eq!(backoff(20).num_seconds(), 6 * 3600);
    }
}
