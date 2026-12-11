//! HTTP API (JSON under `/api`), Server-Sent Events and static frontend.
//!
//! Security model (see SECURITY.md):
//! * binds to 127.0.0.1 by default;
//! * `Host` must be an allowed host name (DNS-rebinding protection);
//! * state-changing requests need the `X-GinHub-Request: 1` header, which
//!   browsers never send cross-site without a CORS preflight (CSRF
//!   protection; no CORS is enabled), and a same-origin `Origin` if present;
//! * an optional access token (`GINHUB_ACCESS_TOKEN`) for LAN exposure.

use std::convert::Infallible;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use futures::Stream;
use serde::Deserialize;
use serde_json::json;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;

use crate::state::AppState;

mod inventory;
mod notifications;
mod operations;
mod system;

pub const CSRF_HEADER: &str = "x-ginhub-request";
pub const TOKEN_COOKIE: &str = "ginhub_token";

#[derive(Debug, Deserialize)]
pub struct Confirm {
    pub plan_id: String,
    #[serde(default)]
    pub confirm: bool,
}

pub fn require_confirm(c: &Confirm) -> crate::error::AppResult<()> {
    if !c.confirm {
        return Err(crate::error::AppError::bad_request("confirmation_required", "Explicit confirmation is required."));
    }
    Ok(())
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(system::health))
        .route("/meta", get(system::meta))
        .route("/auth", post(system::auth))
        .route("/events", get(events))
        .route("/dashboard", get(system::dashboard))
        .route("/tools", get(system::tools))
        .route("/tools/check", post(system::check_tools))
        .route("/tools/update/execute", post(system::tool_update_execute))
        .route("/tools/{id}/update/plan", post(system::tool_update_plan))
        .route("/host-commands", get(system::host_commands))
        .route("/projects", get(system::projects).post(system::add_project))
        .route("/projects/suggestions", get(system::project_suggestions))
        .route("/projects/{id}", axum::routing::patch(system::rename_project).delete(system::remove_project))
        .route("/jobs", get(system::jobs))
        .route("/jobs/{id}", axum::routing::patch(system::configure_job))
        .route("/jobs/{id}/run", post(system::run_job))
        .route("/settings", get(system::get_settings).put(system::put_settings))
        .route("/settings/notifications", get(notifications::get_prefs).put(notifications::put_prefs))
        // Inventory
        .route("/integrations", get(inventory::integrations))
        .route("/integrations/{id}", get(inventory::integration))
        .route("/integrations/{id}/docs", get(inventory::docs))
        .route("/integrations/{id}/compatibility/{tool}", axum::routing::put(inventory::set_compat))
        .route("/installations", get(inventory::installations))
        .route("/installations/{id}", get(inventory::installation))
        .route("/inventory/summary", get(inventory::summary))
        .route("/inventory/facets", get(inventory::facets))
        .route("/inventory/scan", post(inventory::scan))
        .route("/compatibility", get(inventory::matrix))
        .route("/updates", get(inventory::updates))
        .route("/updates/check", post(inventory::check_updates))
        // Operations
        .route("/install/analyze", post(operations::analyze))
        .route("/install/plan", post(operations::install_plan))
        .route("/install/execute", post(operations::install_execute))
        .route("/remove/plan", post(operations::remove_plan))
        .route("/remove/execute", post(operations::remove_execute))
        .route("/toggle/plan", post(operations::toggle_plan))
        .route("/toggle/execute", post(operations::toggle_execute))
        .route("/updates/plan", post(operations::update_plan))
        .route("/updates/execute", post(operations::update_execute))
        .route("/operations", get(operations::history))
        .route("/operations/{id}", get(operations::operation))
        .route("/operations/{id}/rollback", get(operations::rollback_plan).post(operations::rollback_execute))
        .route("/batches/{id}", get(operations::batch))
        .route("/backups", get(operations::backups))
        // Notifications
        .route("/notifications", get(notifications::list))
        .route("/notifications/counts", get(notifications::counts))
        .route("/notifications/read-all", post(notifications::read_all))
        .route("/notifications/{id}", get(notifications::get_one))
        .route("/notifications/{id}/resend", post(notifications::resend))
        .route("/notifications/{id}/{action}", post(notifications::set_state))
        .route("/push/public-key", get(notifications::public_key))
        .route("/push/subscriptions", get(notifications::subscriptions).post(notifications::subscribe))
        .route("/push/subscriptions/lookup", post(notifications::lookup))
        .route(
            "/push/subscriptions/{id}",
            axum::routing::patch(notifications::update_subscription).delete(notifications::delete_subscription),
        )
        .route("/push/test", post(notifications::test_push))
        .fallback(|| async { crate::error::AppError::not_found("endpoint") })
        .layer(tower_http::limit::RequestBodyLimitLayer::new(1024 * 1024));

    let mut app = Router::new().nest("/api", api);
    if let Some(dir) = state.config.static_dir.clone() {
        let index = dir.join("index.html");
        let serve = tower_http::services::ServeDir::new(&dir).fallback(tower_http::services::ServeFile::new(index));
        app = app.fallback_service(serve);
    }
    app.layer(middleware::from_fn_with_state(state.clone(), guard))
        .layer(middleware::from_fn(security_headers))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state)
}

fn host_name(raw: &str) -> String {
    let raw = raw.trim().to_lowercase();
    if raw.starts_with('[') {
        return raw.split(']').next().map(|h| format!("{h}]")).unwrap_or(raw);
    }
    raw.split(':').next().unwrap_or("").to_string()
}

fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| {
        let (k, v) = c.trim().split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

/// Constant-time comparison.
pub fn token_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub fn authenticated(state: &AppState, headers: &HeaderMap) -> bool {
    let Some(expected) = &state.config.access_token else { return true };
    let bearer = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(String::from);
    bearer.or_else(|| cookie(headers, TOKEN_COOKIE)).is_some_and(|t| token_eq(&t, expected))
}

fn deny(status: StatusCode, code: &str, message: &str) -> Response {
    (status, axum::Json(json!({ "error": { "code": code, "message": message } }))).into_response()
}

async fn guard(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let headers = req.headers();
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).map(host_name).unwrap_or_default();
    if !state.config.allowed_hosts.iter().any(|h| h == &host) {
        tracing::warn!(%host, "request rejected: host not allowed");
        return deny(StatusCode::FORBIDDEN, "host_not_allowed", "This host name is not allowed. Add it to GINHUB_ALLOWED_HOSTS.");
    }
    let path = req.uri().path().to_string();
    if path.starts_with("/api/") {
        let mutating = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
        if mutating {
            if headers.get(CSRF_HEADER).and_then(|v| v.to_str().ok()) != Some("1") {
                return deny(StatusCode::FORBIDDEN, "csrf", "Missing X-GinHub-Request header.");
            }
            if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
                let origin_host = url::Url::parse(origin).ok().and_then(|u| u.host_str().map(|h| h.to_lowercase())).unwrap_or_default();
                let origin_host =
                    if origin_host.contains(':') && !origin_host.starts_with('[') { format!("[{origin_host}]") } else { origin_host };
                if origin_host != host {
                    return deny(StatusCode::FORBIDDEN, "cross_origin", "Cross-origin requests are not allowed.");
                }
            }
        }
        let public = matches!(path.as_str(), "/api/health" | "/api/meta" | "/api/auth");
        if !public && !authenticated(&state, headers) {
            return deny(StatusCode::UNAUTHORIZED, "unauthorized", "An access token is required.");
        }
    }
    next.run(req).await
}

async fn security_headers(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; \
             connect-src 'self'; worker-src 'self'; manifest-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
        ),
    );
    h.insert("Permissions-Policy", HeaderValue::from_static("camera=(), microphone=(), geolocation=()"));
    if !path.starts_with("/api/") && !h.contains_key(header::CACHE_CONTROL) {
        let value = if path.starts_with("/assets/") {
            "public, max-age=31536000, immutable"
        } else {
            // index.html, sw.js, manifest: always revalidate.
            "no-cache"
        };
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static(value));
    }
    if path == "/sw.js" {
        h.insert("Service-Worker-Allowed", HeaderValue::from_static("/"));
    }
    res
}

/// Server-Sent Events: real-time notifications, operation progress,
/// inventory and job changes.
async fn events(State(state): State<AppState>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.events.subscribe();
    let hello = futures::stream::once(async { Ok(Event::default().event("hello").data(r#"{"type":"hello"}"#)) });
    let stream = BroadcastStream::new(rx).map(|msg| {
        Ok(match msg {
            Ok(ev) => {
                let data = serde_json::to_string(&ev).unwrap_or_else(|_| "{}".into());
                let name = serde_json::to_value(&ev)
                    .ok()
                    .and_then(|v| v.get("type").and_then(|t| t.as_str().map(String::from)))
                    .unwrap_or_default();
                Event::default().event(name).data(data)
            }
            // The client fell behind: ask it to refetch.
            Err(BroadcastStreamRecvError::Lagged(n)) => {
                Event::default().event("resync").data(format!(r#"{{"type":"resync","missed":{n}}}"#))
            }
        })
    });
    Sse::new(hello.chain(stream)).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

pub fn no_content() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

pub fn empty_body() -> Body {
    Body::empty()
}

#[derive(Debug, serde::Serialize)]
pub struct Page<T: serde::Serialize> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_names() {
        assert_eq!(host_name("localhost:8484"), "localhost");
        assert_eq!(host_name("127.0.0.1"), "127.0.0.1");
        assert_eq!(host_name("[::1]:8484"), "[::1]");
        assert_eq!(host_name("EXAMPLE.lan:1"), "example.lan");
    }

    #[test]
    fn constant_time_eq() {
        assert!(token_eq("abc", "abc"));
        assert!(!token_eq("abc", "abd"));
        assert!(!token_eq("abc", "abcd"));
    }
}
