//! Operation journal: every install, update, removal, toggle and rollback
//! is recorded with its progress, result, errors and backup.

// Dynamic SQL in this module joins only constant fragments and `?` placeholders; values are always bound.
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use sqlx::Row;

use crate::core::time::now_str;
use crate::core::{NotificationCategory, OperationKind, OperationStatus, Priority, Scope, ToolId};
use crate::database::Db;
use crate::events::HubEvent;
use crate::notifications::{self, NewNotification};
use crate::state::AppState;

pub mod backups;

#[derive(Debug, Clone, Default)]
pub struct NewOperation {
    pub batch_id: Option<String>,
    pub kind: Option<OperationKind>,
    pub tool: Option<ToolId>,
    pub scope: Option<Scope>,
    pub project_id: Option<String>,
    pub installation_id: Option<String>,
    pub integration_name: Option<String>,
    pub from_version: Option<String>,
    pub to_version: Option<String>,
    pub details: Value,
}

pub async fn create(state: &AppState, op: NewOperation) -> sqlx::Result<String> {
    let id = uuid::Uuid::now_v7().to_string();
    sqlx::query(
        "INSERT INTO operations (id, batch_id, kind, status, tool, scope, project_id, installation_id, integration_name,
            from_version, to_version, progress, details, created_at)
         VALUES (?, ?, ?, 'pending', ?, ?, ?, ?, ?, ?, ?, 0, ?, ?)",
    )
    .bind(&id)
    .bind(&op.batch_id)
    .bind(op.kind.unwrap_or(OperationKind::Install).as_str())
    .bind(op.tool.map(|t| t.as_str()))
    .bind(op.scope.map(|s| s.as_str()))
    .bind(&op.project_id)
    .bind(&op.installation_id)
    .bind(&op.integration_name)
    .bind(&op.from_version)
    .bind(&op.to_version)
    .bind(if op.details.is_null() { "{}".to_string() } else { op.details.to_string() })
    .bind(now_str())
    .execute(&state.db)
    .await?;
    publish(state, &id).await;
    Ok(id)
}

async fn publish(state: &AppState, id: &str) {
    if let Ok(Some(op)) = get(&state.db, id).await {
        state.events.publish(HubEvent::Operation { operation: op });
    }
}

pub async fn progress(state: &AppState, id: &str, pct: i64, message: &str) {
    let r = sqlx::query(
        "UPDATE operations SET status = 'running', progress = ?, message = ?, started_at = COALESCE(started_at, ?) WHERE id = ?",
    )
    .bind(pct.clamp(0, 100))
    .bind(message)
    .bind(now_str())
    .bind(id)
    .execute(&state.db)
    .await;
    if let Err(e) = r {
        tracing::warn!(operation = id, error = %e, "cannot record progress");
    }
    publish(state, id).await;
}

pub async fn merge_details(state: &AppState, id: &str, extra: Value) {
    let current: Option<String> =
        sqlx::query_scalar("SELECT details FROM operations WHERE id = ?").bind(id).fetch_optional(&state.db).await.ok().flatten();
    let mut details: Value = current.and_then(|c| serde_json::from_str(&c).ok()).unwrap_or(json!({}));
    if let (Some(d), Some(e)) = (details.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            d.insert(k.clone(), v.clone());
        }
    }
    let _ = sqlx::query("UPDATE operations SET details = ? WHERE id = ?").bind(details.to_string()).bind(id).execute(&state.db).await;
}

pub async fn set_backup(state: &AppState, id: &str, backup_id: &str) {
    let _ = sqlx::query("UPDATE operations SET backup_id = ? WHERE id = ?").bind(backup_id).bind(id).execute(&state.db).await;
}

pub async fn set_installation(state: &AppState, id: &str, installation_id: &str) {
    let _ = sqlx::query("UPDATE operations SET installation_id = ? WHERE id = ?").bind(installation_id).bind(id).execute(&state.db).await;
}

pub async fn finish(state: &AppState, id: &str, status: OperationStatus, message: Option<&str>, error: Option<&str>) {
    let r = sqlx::query(
        "UPDATE operations SET status = ?, progress = CASE WHEN ? = 'succeeded' THEN 100 ELSE progress END,
            message = COALESCE(?, message), error = ?, finished_at = ?, started_at = COALESCE(started_at, ?) WHERE id = ?",
    )
    .bind(status.as_str())
    .bind(status.as_str())
    .bind(message)
    .bind(error)
    .bind(now_str())
    .bind(now_str())
    .bind(id)
    .execute(&state.db)
    .await;
    if let Err(e) = r {
        tracing::error!(operation = id, error = %e, "cannot finish operation record");
    }
    tracing::info!(operation = id, status = status.as_str(), error = error.unwrap_or(""), "operation finished");
    publish(state, id).await;
}

/// Records a failure and notifies the user. `restored` tells whether the
/// previous state was restored (critical priority when it was not).
pub async fn fail(state: &AppState, id: &str, error: &str, restored: Option<bool>) {
    let message = match restored {
        Some(true) => Some("The previous state was restored."),
        Some(false) => Some("Automatic restoration failed: manual action is needed."),
        None => None,
    };
    finish(state, id, OperationStatus::Failed, message, Some(error)).await;
    let Ok(Some(op)) = get(&state.db, id).await else { return };
    let priority = if restored == Some(false) { Priority::Critical } else { Priority::High };
    let tool = op["tool"].as_str().and_then(ToolId::parse);
    let mut n = NewNotification::new("operation_failed", NotificationCategory::Installations, priority, format!("opfail:{id}"))
        .params(json!({
            "operation": op["kind"], "name": op["integration_name"], "tool": op["tool"], "error": crate::sources::registry::truncate(error, 300),
            "restored": restored,
        }))
        .installation(op["installation_id"].as_str().map(String::from))
        .project(op["project_id"].as_str().map(String::from))
        .source("GinHub operation", None)
        .action("view_operation", Some(format!("/history?operation={id}")), None);
    if let Some(t) = tool {
        n = n.tool(t);
    }
    if op["kind"] == "update" {
        n.category = Some(NotificationCategory::Updates);
        n.event_type = "update_failed".into();
    }
    notifications::emit_logged(state, n).await;
}

fn row_to_dto(r: &sqlx::sqlite::SqliteRow) -> Value {
    json!({
        "id": r.get::<String, _>("id"),
        "batch_id": r.get::<Option<String>, _>("batch_id"),
        "kind": r.get::<String, _>("kind"),
        "status": r.get::<String, _>("status"),
        "tool": r.get::<Option<String>, _>("tool"),
        "scope": r.get::<Option<String>, _>("scope"),
        "project_id": r.get::<Option<String>, _>("project_id"),
        "project_name": r.try_get::<Option<String>, _>("project_name").unwrap_or(None),
        "installation_id": r.get::<Option<String>, _>("installation_id"),
        "integration_name": r.get::<Option<String>, _>("integration_name"),
        "from_version": r.get::<Option<String>, _>("from_version"),
        "to_version": r.get::<Option<String>, _>("to_version"),
        "progress": r.get::<i64, _>("progress"),
        "message": r.get::<Option<String>, _>("message"),
        "error": r.get::<Option<String>, _>("error"),
        "details": serde_json::from_str::<Value>(&r.get::<String, _>("details")).unwrap_or(Value::Null),
        "backup_id": r.get::<Option<String>, _>("backup_id"),
        "backup_restorable": r.try_get::<Option<i64>, _>("backup_restorable").unwrap_or(None).map(|v| v == 1),
        "backup_restored_at": r.try_get::<Option<String>, _>("backup_restored_at").unwrap_or(None),
        "created_at": r.get::<String, _>("created_at"),
        "started_at": r.get::<Option<String>, _>("started_at"),
        "finished_at": r.get::<Option<String>, _>("finished_at"),
    })
}

const SELECT: &str = "SELECT o.*, (SELECT name FROM projects p WHERE p.id = o.project_id) AS project_name,
    (SELECT restorable FROM backups b WHERE b.id = o.backup_id) AS backup_restorable,
    (SELECT restored_at FROM backups b WHERE b.id = o.backup_id) AS backup_restored_at
    FROM operations o";

pub async fn get(db: &Db, id: &str) -> sqlx::Result<Option<Value>> {
    let row = sqlx::query(AssertSqlSafe(format!("{SELECT} WHERE o.id = ?"))).bind(id).fetch_optional(db).await?;
    Ok(row.as_ref().map(row_to_dto))
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct HistoryQuery {
    pub kind: Option<String>,
    pub status: Option<String>,
    pub tool: Option<String>,
    pub batch_id: Option<String>,
    pub installation_id: Option<String>,
    pub q: Option<String>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

pub async fn list(db: &Db, q: &HistoryQuery) -> sqlx::Result<(Vec<Value>, i64)> {
    let mut w = vec!["1 = 1".to_string()];
    let mut b: Vec<String> = vec![];
    for (col, v) in [
        ("o.kind", &q.kind),
        ("o.status", &q.status),
        ("o.tool", &q.tool),
        ("o.batch_id", &q.batch_id),
        ("o.installation_id", &q.installation_id),
    ] {
        if let Some(v) = v.as_ref().filter(|v| !v.is_empty()) {
            w.push(format!("{col} = ?"));
            b.push(v.clone());
        }
    }
    if let Some(text) = q.q.as_ref().filter(|t| !t.trim().is_empty()) {
        w.push("(o.integration_name LIKE ? OR o.error LIKE ? OR o.details LIKE ?)".into());
        let like = format!("%{}%", text.trim());
        b.extend([like.clone(), like.clone(), like]);
    }
    let where_sql = w.join(" AND ");
    let count_sql = format!("SELECT COUNT(*) FROM operations o WHERE {where_sql}");
    let mut cq = sqlx::query_scalar::<_, i64>(AssertSqlSafe(count_sql));
    for v in &b {
        cq = cq.bind(v);
    }
    let total = cq.fetch_one(db).await?;
    let size = q.page_size.unwrap_or(50).clamp(1, 200) as i64;
    let page = q.page.unwrap_or(1).max(1) as i64;
    let sql = format!("{SELECT} WHERE {where_sql} ORDER BY o.created_at DESC LIMIT ? OFFSET ?");
    let mut query = sqlx::query(AssertSqlSafe(sql));
    for v in &b {
        query = query.bind(v);
    }
    let rows = query.bind(size).bind((page - 1) * size).fetch_all(db).await?;
    Ok((rows.iter().map(row_to_dto).collect(), total))
}

/// Batch progress overview.
pub async fn batch(db: &Db, batch_id: &str) -> sqlx::Result<Value> {
    let rows =
        sqlx::query(AssertSqlSafe(format!("{SELECT} WHERE o.batch_id = ? ORDER BY o.created_at"))).bind(batch_id).fetch_all(db).await?;
    let ops: Vec<Value> = rows.iter().map(row_to_dto).collect();
    let count = |s: &str| ops.iter().filter(|o| o["status"] == s).count();
    let done = ops.iter().all(|o| !matches!(o["status"].as_str(), Some("pending" | "running")));
    Ok(json!({
        "batch_id": batch_id,
        "done": done,
        "total": ops.len(),
        "succeeded": count("succeeded"),
        "failed": count("failed"),
        "skipped": count("skipped"),
        "running": count("running"),
        "pending": count("pending"),
        "interrupted": count("interrupted"),
        "operations": ops,
    }))
}

/// Marks a batch as running until [`publish_batch_finished`].
pub fn begin_batch(state: &AppState, batch_id: &str) {
    state.active_batches.lock().unwrap_or_else(|e| e.into_inner()).insert(batch_id.to_string());
}

/// Batch progress as served by the API: `done` only once the batch worker
/// has finished everything, including the inventory scan that follows.
pub async fn batch_status(state: &AppState, batch_id: &str) -> sqlx::Result<Value> {
    let mut value = batch(&state.db, batch_id).await?;
    if state.active_batches.lock().unwrap_or_else(|e| e.into_inner()).contains(batch_id) {
        value["done"] = Value::Bool(false);
    }
    Ok(value)
}

pub async fn publish_batch_finished(state: &AppState, batch_id: &str) {
    state.active_batches.lock().unwrap_or_else(|e| e.into_inner()).remove(batch_id);
    if let Ok(summary) = batch(&state.db, batch_id).await {
        state.events.publish(HubEvent::BatchFinished { batch_id: batch_id.to_string(), summary });
    }
}

/// Startup recovery: operations left pending/running by a crash or restart
/// are marked interrupted and reported.
pub async fn recover_interrupted(state: &AppState) -> anyhow::Result<usize> {
    let rows = sqlx::query(
        "SELECT id, kind, tool, integration_name, installation_id, project_id FROM operations WHERE status IN ('pending','running')",
    )
    .fetch_all(&state.db)
    .await?;
    let ts = now_str();
    for r in &rows {
        let id: String = r.get("id");
        sqlx::query(
            "UPDATE operations SET status = 'interrupted', finished_at = ?, error = COALESCE(error, 'Interrupted by a restart of GinHub') WHERE id = ?",
        )
        .bind(&ts)
        .bind(&id)
        .execute(&state.db)
        .await?;
        let tool: Option<String> = r.get("tool");
        let mut n = NewNotification::new("operation_interrupted", NotificationCategory::System, Priority::High, format!("opint:{id}"))
            .params(
                json!({ "operation": r.get::<String, _>("kind"), "name": r.get::<Option<String>, _>("integration_name"), "tool": tool }),
            )
            .installation(r.get("installation_id"))
            .project(r.get("project_id"))
            .source("GinHub startup recovery", None)
            .action("view_operation", Some(format!("/history?operation={id}")), None);
        if let Some(t) = tool.as_deref().and_then(ToolId::parse) {
            n = n.tool(t);
        }
        notifications::emit_logged(state, n).await;
    }
    if !rows.is_empty() {
        tracing::warn!(count = rows.len(), "marked interrupted operations");
    }
    Ok(rows.len())
}
