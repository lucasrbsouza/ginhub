//! Notification center, preferences and Web Push subscriptions.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::notification_delivery as delivery;
use crate::notifications::{self, ListQuery, NotificationPrefs};
use crate::state::AppState;

pub async fn list(State(state): State<AppState>, Query(q): Query<ListQuery>) -> AppResult<Json<Value>> {
    let (items, total) = notifications::list(&state.db, &q).await?;
    Ok(Json(json!({ "items": items, "total": total, "page": q.page.unwrap_or(1), "page_size": q.page_size.unwrap_or(30) })))
}

pub async fn counts(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(notifications::counts(&state.db).await?))
}

pub async fn get_one(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    Ok(Json(notifications::get(&state.db, &id).await?.ok_or_else(|| AppError::not_found("notification"))?))
}

pub async fn set_state(State(state): State<AppState>, Path((id, action)): Path<(String, String)>) -> AppResult<Json<Value>> {
    if !matches!(action.as_str(), "read" | "unread" | "archive" | "unarchive" | "dismiss") {
        return Err(AppError::not_found("action"));
    }
    if !notifications::set_state(&state, &id, &action).await? && notifications::get(&state.db, &id).await?.is_none() {
        return Err(AppError::not_found("notification"));
    }
    Ok(Json(notifications::get(&state.db, &id).await?.unwrap_or(Value::Null)))
}

pub async fn read_all(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "updated": notifications::mark_all_read(&state).await? })))
}

pub async fn resend(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    notifications::get(&state.db, &id).await?.ok_or_else(|| AppError::not_found("notification"))?;
    Ok(Json(json!({ "queued": delivery::requeue(&state, &id).await? })))
}

pub async fn get_prefs(State(state): State<AppState>) -> Json<Value> {
    Json(serde_json::to_value(notifications::load_prefs(&state.db).await).unwrap_or_default())
}

pub async fn put_prefs(State(state): State<AppState>, Json(prefs): Json<NotificationPrefs>) -> AppResult<Json<Value>> {
    if prefs.max_push_per_hour > 1000 || prefs.dedup_window_hours > 24 * 30 || !(1..=3650).contains(&prefs.retention_days) {
        return Err(AppError::bad_request("invalid_preferences", "A value is out of range."));
    }
    if !(-14 * 60..=14 * 60).contains(&prefs.utc_offset_minutes) {
        return Err(AppError::bad_request("invalid_preferences", "Invalid UTC offset."));
    }
    if !matches!(prefs.push_language.as_str(), "pt-BR" | "en-US") {
        return Err(AppError::bad_request("invalid_preferences", "Unsupported language."));
    }
    notifications::save_prefs(&state.db, &prefs).await?;
    Ok(Json(serde_json::to_value(prefs).unwrap_or_default()))
}

pub async fn public_key(State(state): State<AppState>) -> Json<Value> {
    Json(json!({ "public_key": state.vapid.public_key() }))
}

pub async fn subscriptions(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "items": delivery::list_subscriptions(&state).await? })))
}

#[derive(Deserialize)]
pub struct Keys {
    p256dh: String,
    auth: String,
}

#[derive(Deserialize)]
pub struct SubscribeBody {
    endpoint: String,
    keys: Keys,
    label: Option<String>,
}

pub async fn subscribe(State(state): State<AppState>, headers: HeaderMap, Json(body): Json<SubscribeBody>) -> AppResult<Response> {
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok());
    let id = delivery::subscribe(&state, &body.endpoint, &body.keys.p256dh, &body.keys.auth, body.label.as_deref(), ua)
        .await
        .map_err(|e| AppError::bad_request("invalid_subscription", e.to_string()))?;
    tracing::info!(subscription = %id, host = %crate::sources::http::host_of(&body.endpoint), "push subscription stored");
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))).into_response())
}

#[derive(Deserialize)]
pub struct LookupBody {
    endpoint: String,
}

pub async fn lookup(State(state): State<AppState>, Json(body): Json<LookupBody>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "id": delivery::find_by_endpoint(&state, &body.endpoint).await? })))
}

#[derive(Deserialize)]
pub struct UpdateSubscription {
    label: Option<String>,
    enabled: Option<bool>,
}

pub async fn update_subscription(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<UpdateSubscription>,
) -> AppResult<Json<Value>> {
    if !delivery::update_subscription(&state, &id, body.label.as_deref(), body.enabled).await? {
        return Err(AppError::not_found("subscription"));
    }
    Ok(Json(json!({ "items": delivery::list_subscriptions(&state).await? })))
}

pub async fn delete_subscription(State(state): State<AppState>, Path(id): Path<String>) -> AppResult<Response> {
    if !delivery::delete_subscription(&state, &id).await? {
        return Err(AppError::not_found("subscription"));
    }
    Ok(super::no_content())
}

#[derive(Deserialize, Default)]
pub struct TestBody {
    subscription_id: Option<String>,
}

pub async fn test_push(State(state): State<AppState>, body: Option<Json<TestBody>>) -> AppResult<Response> {
    let sub = body.and_then(|b| b.0.subscription_id);
    let id = delivery::send_test(&state, sub.as_deref()).await.map_err(|e| AppError::bad_request("no_subscription", e.to_string()))?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "notification_id": id }))).into_response())
}
