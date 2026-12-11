//! Health, metadata, dashboard, tools, projects, jobs and settings.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{TOKEN_COOKIE, authenticated, token_eq};
use crate::error::{AppError, AppResult};
use crate::scheduler::{self, JobId};
use crate::state::AppState;

pub async fn health(State(state): State<AppState>) -> Response {
    let db_ok = sqlx::query_scalar::<_, i64>("SELECT 1").fetch_one(&state.db).await.is_ok();
    let worker = scheduler::worker_status(&state.db).await.unwrap_or(Value::Null);
    let heartbeats: serde_json::Map<String, Value> =
        state.heartbeats.lock().await.iter().map(|(k, v)| (k.clone(), json!(crate::core::time::to_str(*v)))).collect();
    let status = if db_ok { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    (
        status,
        Json(json!({
            "status": if db_ok { "ok" } else { "degraded" },
            "version": env!("CARGO_PKG_VERSION"),
            "started_at": crate::core::time::to_str(state.started_at),
            "uptime_secs": (chrono::Utc::now() - state.started_at).num_seconds(),
            "database": db_ok,
            "worker_enabled": state.config.worker_enabled,
            "worker": worker,
            "heartbeats": heartbeats,
            "sse_clients": state.events.subscriber_count(),
        })),
    )
        .into_response()
}

pub async fn meta(State(state): State<AppState>, headers: HeaderMap) -> Json<Value> {
    let auth = authenticated(&state, &headers);
    let mut v = json!({
        "name": "GinHub",
        "version": env!("CARGO_PKG_VERSION"),
        "access_token_required": state.config.access_token.is_some(),
        "authenticated": auth,
        "vapid_public_key": state.vapid.public_key(),
        "repository": "https://github.com/lucasrbsouza/ginhub",
    });
    if auth {
        v["home"] = json!(state.config.home);
        v["project_roots"] = json!(state.config.project_roots);
        v["writable_roots"] = json!(state.safe.roots());
        v["data_dir"] = json!(state.config.data_dir);
        v["host_probe"] = json!(crate::adapters::host_probe::HostProbe::load(&state.config.host_probe_path()).map(|p| p.generated_at));
        v["worker_enabled"] = json!(state.config.worker_enabled);
        v["watch_enabled"] = json!(state.config.watch_enabled);
        v["github_token"] = json!(state.config.github_token.is_some());
    }
    Json(v)
}

#[derive(Deserialize)]
pub struct AuthBody {
    token: String,
}

pub async fn auth(State(state): State<AppState>, Json(body): Json<AuthBody>) -> Response {
    let Some(expected) = &state.config.access_token else {
        return Json(json!({ "authenticated": true, "required": false })).into_response();
    };
    if !token_eq(body.token.trim(), expected) {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        return AppError::Unauthorized.into_response();
    }
    let cookie = format!("{TOKEN_COOKIE}={}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000", body.token.trim());
    let mut res = Json(json!({ "authenticated": true })).into_response();
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    res
}

pub async fn dashboard(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let inventory = crate::inventory::query::summary(&state.db).await?;
    let notifications = crate::notifications::counts(&state.db).await?;
    let jobs = scheduler::list(&state.db).await?;
    let worker = scheduler::worker_status(&state.db).await?;
    let tools = crate::tool_updates::list(&state).await?;
    let (recent_ops, _) =
        crate::operations::list(&state.db, &crate::operations::HistoryQuery { page_size: Some(6), ..Default::default() }).await?;
    let (recent_notes, _) = crate::notifications::list(
        &state.db,
        &crate::notifications::ListQuery { status: Some("unread".into()), page_size: Some(5), ..Default::default() },
    )
    .await?;
    let projects = crate::projects::list(&state.db).await?;
    let subscriptions = crate::notification_delivery::list_subscriptions(&state).await?;
    Ok(Json(json!({
        "inventory": inventory,
        "notifications": notifications,
        "jobs": jobs,
        "worker": worker,
        "worker_enabled": state.config.worker_enabled,
        "tools": tools.iter().map(|t| json!({
            "id": t["id"], "name": t["name"], "detected": t["detected"], "installed_version": t["installed_version"],
            "latest_version": t["latest_version"], "update_available": t["update_available"], "counts": t["counts"],
            "latest_checked_at": t["latest_checked_at"],
        })).collect::<Vec<_>>(),
        "recent_operations": recent_ops,
        "recent_notifications": recent_notes,
        "projects": projects.len(),
        "push_subscriptions": subscriptions.iter().filter(|s| s.enabled).count(),
    })))
}

pub async fn tools(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "items": crate::tool_updates::list(&state).await? })))
}

pub async fn host_commands(State(state): State<AppState>) -> Json<Value> {
    Json(serde_json::to_value(crate::host_commands::status(&state.config)).unwrap_or_default())
}

pub async fn tool_update_plan(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let tool = crate::core::ToolId::parse(&id).ok_or_else(|| AppError::bad_request("unknown_tool", "Unknown tool."))?;
    let plan = crate::tool_updates::plan_update(&state, tool).await?;
    Ok(Json(serde_json::to_value(plan).map_err(anyhow::Error::from)?))
}

pub async fn tool_update_execute(State(state): State<AppState>, Json(body): Json<super::Confirm>) -> AppResult<Response> {
    super::require_confirm(&body)?;
    let batch_id = crate::tool_updates::execute_update(&state, &body.plan_id).await?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "batch_id": batch_id }))).into_response())
}

pub async fn check_tools(State(state): State<AppState>) -> AppResult<Response> {
    let started = crate::background_worker::trigger(&state, JobId::CheckToolUpdates, "manual").await?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "started": started }))).into_response())
}

pub async fn projects(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "items": crate::projects::list(&state.db).await?, "roots": state.config.project_roots })))
}

#[derive(Deserialize)]
pub struct AddProject {
    path: String,
    name: Option<String>,
}

pub async fn add_project(State(state): State<AppState>, Json(body): Json<AddProject>) -> AppResult<Response> {
    let project = crate::projects::add(&state, &body.path, body.name.as_deref()).await?;
    let _ = crate::background_worker::trigger(&state, JobId::InventoryScan, "manual").await;
    Ok((StatusCode::CREATED, Json(project)).into_response())
}

#[derive(Deserialize)]
pub struct RenameProject {
    name: String,
}

pub async fn rename_project(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<RenameProject>,
) -> AppResult<Json<Value>> {
    Ok(Json(serde_json::to_value(crate::projects::rename(&state, &id, &body.name).await?).unwrap_or_default()))
}

pub async fn remove_project(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Response> {
    crate::projects::remove(&state, &id).await?;
    state.events.publish(crate::events::HubEvent::InventoryChanged { summary: json!({ "project_removed": id }) });
    Ok(super::no_content())
}

pub async fn project_suggestions(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let registered: Vec<String> = crate::projects::list(&state.db).await?.into_iter().map(|p| p.path).collect();
    let roots = state.config.project_roots.clone();
    let items =
        tokio::task::spawn_blocking(move || crate::projects::suggestions(&roots, &registered)).await.map_err(anyhow::Error::from)?;
    Ok(Json(json!({ "items": items })))
}

pub async fn jobs(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "items": scheduler::list(&state.db).await?, "worker": scheduler::worker_status(&state.db).await?,
        "worker_enabled": state.config.worker_enabled })))
}

fn job(id: &str) -> AppResult<JobId> {
    JobId::parse(id).ok_or_else(|| AppError::not_found("job"))
}

pub async fn run_job(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Response> {
    let started = crate::background_worker::trigger(&state, job(&id)?, "manual").await?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "started": started }))).into_response())
}

#[derive(Deserialize)]
pub struct JobConfig {
    interval_secs: Option<i64>,
    enabled: Option<bool>,
}

pub async fn configure_job(State(state): State<AppState>, Path(id): Path<String>, Json(body): Json<JobConfig>) -> AppResult<Json<Value>> {
    scheduler::configure(&state.db, job(&id)?, body.interval_secs, body.enabled)
        .await
        .map_err(|e| AppError::bad_request("invalid_job_config", e.to_string()))?;
    state.scheduler_wake.notify_one();
    Ok(Json(json!({ "items": scheduler::list(&state.db).await? })))
}

pub async fn get_settings(State(state): State<AppState>) -> Json<Value> {
    Json(serde_json::to_value(crate::settings::load(&state.db).await).unwrap_or_default())
}

pub async fn put_settings(State(state): State<AppState>, Json(body): Json<crate::settings::HubSettings>) -> AppResult<Json<Value>> {
    body.validate().map_err(|e| AppError::bad_request("invalid_settings", e))?;
    crate::settings::save(&state.db, &body).await?;
    Ok(Json(serde_json::to_value(body).unwrap_or_default()))
}
