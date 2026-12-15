use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use sea_orm::DbErr;
use serde::Serialize;
use utoipa::ToSchema;

/// Envelope for every JSON response: `code` is 0 on success, otherwise the HTTP status.
#[derive(Debug, Serialize, ToSchema)]
pub struct ApiResponse<T> {
    pub code: u16,
    pub msg: String,
    pub data: Option<T>,
}

pub type ApiResult<T> = Result<Json<ApiResponse<T>>, AppError>;

pub fn ok<T>(data: T) -> ApiResult<T> {
    Ok(Json(ApiResponse { code: 0, msg: "ok".into(), data: Some(data) }))
}

pub fn ok_empty() -> ApiResult<()> {
    Ok(Json(ApiResponse { code: 0, msg: "ok".into(), data: None }))
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    BadRequest(String),
    #[error("not logged in or session expired")]
    Unauthorized,
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    /// The login needs a (correct) captcha; the client should show one and retry.
    #[error("{0}")]
    CaptchaRequired(String),
    #[error("{0}")]
    TooManyRequests(String),
    /// A service we depend on (the AI model) failed; its message is shown.
    #[error("{0}")]
    BadGateway(String),
    #[error(transparent)]
    Db(#[from] DbErr),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

impl AppError {
    pub fn internal(e: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Internal(e.into())
    }
    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self::BadRequest(msg.into())
    }
    pub fn not_found(what: &str) -> Self {
        Self::NotFound(format!("{what} not found"))
    }
}

/// What a failed request's response carries for the error log.
#[derive(Clone, Debug)]
pub struct ErrorDetail {
    pub level: &'static str,
    pub message: std::sync::Arc<str>,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::CaptchaRequired(_) => StatusCode::PRECONDITION_REQUIRED,
            Self::TooManyRequests(_) => StatusCode::TOO_MANY_REQUESTS,
            Self::BadGateway(_) => StatusCode::BAD_GATEWAY,
            Self::Db(_) | Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let detail = status.is_server_error().then(|| format!("{self:?}"));
        let msg = if status.is_server_error() && !matches!(self, Self::BadGateway(_)) {
            tracing::error!(error = ?self, "request failed");
            "internal server error".to_string()
        } else {
            self.to_string()
        };
        let body: ApiResponse<()> = ApiResponse { code: status.as_u16(), msg, data: None };
        let mut res = (status, Json(body)).into_response();
        // For the error log (see `middleware::errlog`); the caller only sees the generic message.
        if let Some(detail) = detail {
            res.extensions_mut().insert(ErrorDetail { level: "error", message: detail.into() });
        }
        res
    }
}
