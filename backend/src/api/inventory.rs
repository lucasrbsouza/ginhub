//! Inventory, compatibility, documentation and update-status endpoints.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::adapters::Resolution;
use crate::core::{InstallStatus, ToolId};
use crate::error::{AppError, AppResult};
use crate::inventory::query::{self, Filter};
use crate::inventory::stored::{self, StoredInstallation};
use crate::scheduler::JobId;
use crate::state::AppState;

fn page(f: &Filter) -> (u32, u32) {
    (f.page.unwrap_or(1).max(1), f.page_size.unwrap_or(50).clamp(1, 500))
}

pub async fn integrations(State(state): State<AppState>, Query(f): Query<Filter>) -> AppResult<Json<Value>> {
    let (items, total) = query::list_integrations(&state.db, &f).await?;
    let (p, s) = page(&f);
    Ok(Json(json!({ "items": items, "total": total, "page": p, "page_size": s })))
}

pub async fn installations(State(state): State<AppState>, Query(f): Query<Filter>) -> AppResult<Json<Value>> {
    let (items, total) = query::list_installations(&state.db, &f).await?;
    let (p, s) = page(&f);
    Ok(Json(json!({ "items": items, "total": total, "page": p, "page_size": s })))
}

pub async fn matrix(State(state): State<AppState>, Query(f): Query<Filter>) -> AppResult<Json<Value>> {
    let (items, total) = query::matrix(&state.db, &f).await?;
    let (p, s) = page(&f);
    Ok(Json(json!({ "items": items, "total": total, "page": p, "page_size": s, "tools": ToolId::ALL })))
}

pub async fn updates(State(state): State<AppState>, Query(f): Query<Filter>) -> AppResult<Json<Value>> {
    let (items, total) = crate::update_manager::list(&state, &f).await?;
    let (p, s) = page(&f);
    let last = crate::scheduler::list(&state.db).await?.into_iter().find(|j| j["id"] == JobId::CheckIntegrationUpdates.as_str());
    Ok(Json(json!({ "items": items, "total": total, "page": p, "page_size": s, "job": last })))
}

/// What can be done with an installation, and by whom.
pub fn capabilities(state: &AppState, inst: &StoredInstallation) -> Value {
    let ctx = state.adapter_context();
    let Some(adapter) = state.adapter(inst.tool) else { return Value::Null };
    let describe = |m: crate::core::Mechanism, commands: Vec<String>, reason: Option<String>| json!({ "mechanism": m, "commands": commands, "reason": reason });
    let view = inst.view();
    let enable = inst.status != InstallStatus::Active;
    let toggle = match adapter.toggle(&ctx, &view, enable) {
        Resolution::Hub(_) => describe(crate::core::Mechanism::Hub, vec![], None),
        Resolution::Command { commands, reason } => describe(crate::core::Mechanism::Command, commands, Some(reason)),
        Resolution::Unsupported { reason } => describe(crate::core::Mechanism::Unsupported, vec![], Some(reason)),
    };
    let remove = if inst.read_only {
        describe(crate::core::Mechanism::Unsupported, vec![], Some("Read-only installation.".into()))
    } else {
        match adapter.removal(&ctx, &view) {
            Resolution::Hub(_) => describe(crate::core::Mechanism::Hub, vec![], None),
            Resolution::Command { commands, reason } => describe(crate::core::Mechanism::Command, commands, Some(reason)),
            Resolution::Unsupported { reason } => describe(crate::core::Mechanism::Unsupported, vec![], Some(reason)),
        }
    };
    json!({ "toggle": toggle, "toggle_to": if enable { "enable" } else { "disable" }, "remove": remove })
}

pub async fn integration(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let mut v = query::integration(&state.db, &id).await?.ok_or_else(|| AppError::not_found("integration"))?;
    if let Some(list) = v["installations"].as_array_mut() {
        for item in list.iter_mut() {
            if let Some(iid) = item["id"].as_str()
                && let Some(inst) = stored::load(&state.db, iid).await?
            {
                item["capabilities"] = capabilities(&state, &inst);
            }
        }
    }
    let (ops, _) = crate::operations::list(
        &state.db,
        &crate::operations::HistoryQuery { q: v["name"].as_str().map(String::from), page_size: Some(20), ..Default::default() },
    )
    .await?;
    v["operations"] = json!(ops);
    Ok(Json(v))
}

pub async fn installation(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let mut v = query::installation(&state.db, &id).await?.ok_or_else(|| AppError::not_found("installation"))?;
    if let Some(inst) = stored::load(&state.db, &id).await? {
        v["capabilities"] = capabilities(&state, &inst);
        v["backups"] = serde_json::to_value(crate::operations::backups::list(&state, Some(&id)).await?).unwrap_or_default();
    }
    Ok(Json(v))
}

pub async fn docs(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let doc = crate::documentation::for_integration(&state, &id).await?.ok_or_else(|| AppError::not_found("integration"))?;
    Ok(Json(doc))
}

#[derive(Deserialize)]
pub struct CompatBody {
    works: Option<bool>,
    #[serde(default)]
    note: String,
}

pub async fn set_compat(
    State(state): State<AppState>,
    Path((id, tool)): Path<(String, String)>,
    Json(body): Json<CompatBody>,
) -> AppResult<Json<Value>> {
    let tool = ToolId::parse(&tool).ok_or_else(|| AppError::bad_request("unknown_tool", "Unknown tool."))?;
    query::integration(&state.db, &id).await?.ok_or_else(|| AppError::not_found("integration"))?;
    crate::inventory::set_user_compatibility(&state, &id, tool, body.works, &body.note).await?;
    Ok(Json(json!({ "items": query::compatibility(&state.db, &id).await? })))
}

pub async fn summary(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(query::summary(&state.db).await?))
}

pub async fn facets(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(query::facets(&state.db).await?))
}

pub async fn scan(State(state): State<AppState>) -> AppResult<Response> {
    let started = crate::background_worker::trigger(&state, JobId::InventoryScan, "manual").await?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "started": started }))).into_response())
}

#[derive(Deserialize, Default)]
pub struct CheckBody {
    installation_ids: Option<Vec<String>>,
}

pub async fn check_updates(State(state): State<AppState>, body: Option<Json<CheckBody>>) -> AppResult<Response> {
    let ids = body.and_then(|b| b.0.installation_ids).filter(|v| !v.is_empty());
    match ids {
        None => {
            let started = crate::background_worker::trigger(&state, JobId::CheckIntegrationUpdates, "manual").await?;
            Ok((StatusCode::ACCEPTED, Json(json!({ "started": started }))).into_response())
        }
        Some(ids) => {
            let st = state.clone();
            tokio::spawn(async move {
                if let Err(e) = crate::update_manager::check(&st, Some(&ids)).await {
                    tracing::warn!(error = %e, "targeted update check failed");
                }
            });
            Ok((StatusCode::ACCEPTED, Json(json!({ "started": true }))).into_response())
        }
    }
}
