//! Install, remove, toggle, update, rollback and history endpoints.
//! Every modifying operation is two-step: `plan` (preview) then `execute`
//! with `{ plan_id, confirm: true }`.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Confirm, require_confirm};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

fn accepted(batch_id: String) -> Response {
    (StatusCode::ACCEPTED, Json(json!({ "batch_id": batch_id }))).into_response()
}

#[derive(Deserialize)]
pub struct AnalyzeBody {
    url: String,
    #[serde(rename = "ref")]
    reference: Option<String>,
}

pub async fn analyze(State(state): State<AppState>, Json(body): Json<AnalyzeBody>) -> AppResult<Json<Value>> {
    let dto = crate::installation::analyze(&state, &body.url, body.reference.as_deref()).await?;
    Ok(Json(serde_json::to_value(dto).map_err(anyhow::Error::from)?))
}

#[derive(Deserialize)]
pub struct InstallPlanBody {
    analysis_id: String,
    selections: Vec<crate::installation::Selection>,
}

pub async fn install_plan(State(state): State<AppState>, Json(body): Json<InstallPlanBody>) -> AppResult<Json<Value>> {
    let plan = crate::installation::plan(&state, &body.analysis_id, &body.selections).await?;
    Ok(Json(serde_json::to_value(plan).map_err(anyhow::Error::from)?))
}

pub async fn install_execute(State(state): State<AppState>, Json(body): Json<Confirm>) -> AppResult<Response> {
    require_confirm(&body)?;
    Ok(accepted(crate::installation::execute(&state, &body.plan_id).await?))
}

#[derive(Deserialize)]
pub struct IdsBody {
    installation_ids: Vec<String>,
}

pub async fn remove_plan(State(state): State<AppState>, Json(body): Json<IdsBody>) -> AppResult<Json<Value>> {
    let plan = crate::uninstallation::plan(&state, &body.installation_ids).await?;
    Ok(Json(serde_json::to_value(plan).map_err(anyhow::Error::from)?))
}

pub async fn remove_execute(State(state): State<AppState>, Json(body): Json<Confirm>) -> AppResult<Response> {
    require_confirm(&body)?;
    Ok(accepted(crate::uninstallation::execute(&state, &body.plan_id).await?))
}

#[derive(Deserialize)]
pub struct ToggleBody {
    installation_ids: Vec<String>,
    enable: bool,
}

pub async fn toggle_plan(State(state): State<AppState>, Json(body): Json<ToggleBody>) -> AppResult<Json<Value>> {
    let plan = crate::activation::plan(&state, &body.installation_ids, body.enable).await?;
    Ok(Json(serde_json::to_value(plan).map_err(anyhow::Error::from)?))
}

pub async fn toggle_execute(State(state): State<AppState>, Json(body): Json<Confirm>) -> AppResult<Response> {
    require_confirm(&body)?;
    Ok(accepted(crate::activation::execute(&state, &body.plan_id).await?))
}

#[derive(Deserialize)]
pub struct UpdatePlanBody {
    installation_ids: Vec<String>,
    #[serde(default)]
    policy: crate::update_manager::apply::ConflictPolicy,
    #[serde(default)]
    include_pinned: bool,
    /// Installation id → SHA-256 of a marketplace-declared command the user
    /// approved after reviewing it.
    #[serde(default)]
    accept_commands: std::collections::HashMap<String, String>,
}

pub async fn update_plan(State(state): State<AppState>, Json(body): Json<UpdatePlanBody>) -> AppResult<Json<Value>> {
    let plan =
        crate::update_manager::apply::plan(&state, &body.installation_ids, body.policy, body.include_pinned, &body.accept_commands).await?;
    Ok(Json(serde_json::to_value(plan).map_err(anyhow::Error::from)?))
}

pub async fn update_execute(State(state): State<AppState>, Json(body): Json<Confirm>) -> AppResult<Response> {
    require_confirm(&body)?;
    Ok(accepted(crate::update_manager::apply::execute(&state, &body.plan_id).await?))
}

pub async fn history(State(state): State<AppState>, Query(q): Query<crate::operations::HistoryQuery>) -> AppResult<Json<Value>> {
    let (items, total) = crate::operations::list(&state.db, &q).await?;
    Ok(Json(json!({ "items": items, "total": total, "page": q.page.unwrap_or(1), "page_size": q.page_size.unwrap_or(50) })))
}

pub async fn operation(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let mut op = crate::operations::get(&state.db, &id).await?.ok_or_else(|| AppError::not_found("operation"))?;
    if let Some(b) = op["backup_id"].as_str() {
        op["backup"] = serde_json::to_value(crate::operations::backups::get(&state, b).await?).unwrap_or_default();
    }
    Ok(Json(op))
}

pub async fn batch(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    Ok(Json(crate::operations::batch_status(&state, &id).await?))
}

pub async fn rollback_plan(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let plan = crate::uninstallation::rollback_plan(&state, &id).await?;
    Ok(Json(serde_json::to_value(plan).map_err(anyhow::Error::from)?))
}

#[derive(Deserialize)]
pub struct RollbackBody {
    #[serde(default)]
    confirm: bool,
}

pub async fn rollback_execute(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<RollbackBody>,
) -> AppResult<Response> {
    if !body.confirm {
        return Err(AppError::bad_request("confirmation_required", "Explicit confirmation is required."));
    }
    let op = crate::uninstallation::rollback_execute(&state, &id).await?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "operation_id": op }))).into_response())
}

#[derive(Deserialize)]
pub struct BackupQuery {
    installation_id: Option<String>,
}

pub async fn backups(State(state): State<AppState>, Query(q): Query<BackupQuery>) -> AppResult<Json<Value>> {
    let items = crate::operations::backups::list(&state, q.installation_id.as_deref()).await?;
    Ok(Json(json!({ "items": items })))
}
