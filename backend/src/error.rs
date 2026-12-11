//! Error type shared by the API layer. Every error becomes a JSON body:
//! `{ "error": { "code": "...", "message": "...", "details": ... } }`.
//! `code` is stable and used by the frontend to pick a translated message.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{message}")]
    BadRequest { code: &'static str, message: String, details: Option<Value> },
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{message}")]
    Conflict { code: &'static str, message: String, details: Option<Value> },
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("unauthorized")]
    Unauthorized,
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        AppError::BadRequest { code, message: message.into(), details: None }
    }

    pub fn bad_request_with(code: &'static str, message: impl Into<String>, details: Value) -> Self {
        AppError::BadRequest { code, message: message.into(), details: Some(details) }
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        AppError::Conflict { code, message: message.into(), details: None }
    }

    pub fn not_found(what: impl Into<String>) -> Self {
        AppError::NotFound(what.into())
    }

    fn parts(&self) -> (StatusCode, &'static str, Option<Value>) {
        match self {
            AppError::BadRequest { code, details, .. } => (StatusCode::BAD_REQUEST, code, details.clone()),
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found", None),
            AppError::Conflict { code, details, .. } => (StatusCode::CONFLICT, code, details.clone()),
            AppError::Forbidden(_) => (StatusCode::FORBIDDEN, "forbidden", None),
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized", None),
            AppError::Unsupported(_) => (StatusCode::UNPROCESSABLE_ENTITY, "unsupported", None),
            AppError::Database(_) => (StatusCode::INTERNAL_SERVER_ERROR, "database_error", None),
            AppError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error", None),
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code, details) = self.parts();
        let message = match &self {
            // Never leak internal error chains verbatim beyond the message itself.
            AppError::Database(e) => {
                tracing::error!(error = %e, "database error");
                "A database error occurred.".to_string()
            }
            AppError::Internal(e) => {
                tracing::error!(error = ?e, "internal error");
                format!("{e:#}")
            }
            other => other.to_string(),
        };
        let body = json!({ "error": { "code": code, "message": message, "details": details } });
        (status, Json(body)).into_response()
    }
}

/// Domain-level failure that carries a stable code (used by services).
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct DomainError {
    pub code: &'static str,
    pub message: String,
}

impl DomainError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        DomainError { code, message: message.into() }
    }
}

impl From<DomainError> for AppError {
    fn from(e: DomainError) -> Self {
        AppError::BadRequest { code: e.code, message: e.message, details: None }
    }
}
