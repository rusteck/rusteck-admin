//! Records failed requests (500s and panics) in `sys_error_logs`.
//!
//! Wraps the whole API. A panic becomes a 500 with the usual envelope; the caller sees only
//! "internal server error", and the details are kept for the error log page.

use std::{any::Any, sync::Arc};

use axum::{
    Json,
    extract::{OriginalUri, Request, State},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};
use chrono::Utc;
use sea_orm::{ActiveModelTrait, Set};

use crate::{
    entity::error_log,
    error::{ApiResponse, ErrorDetail},
    middleware::auth::Caller,
    state::AppState,
};

/// Messages are cut to this many characters.
const MAX_MESSAGE: usize = 8_000;

/// For `CatchPanicLayer`: the panic as a 500, with its message kept for [`record`].
pub fn panic_response(err: Box<dyn Any + Send + 'static>) -> Response {
    let message = err
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| err.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| "panic with a non-string payload".to_owned());
    tracing::error!(%message, "request handler panicked");
    let body: ApiResponse<()> = ApiResponse { code: 500, msg: "internal server error".into(), data: None };
    let mut res = (StatusCode::INTERNAL_SERVER_ERROR, Json(body)).into_response();
    res.extensions_mut().insert(ErrorDetail { level: "panic", message: message.into() });
    res
}

pub async fn record(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let method = req.method().to_string();
    let path = req.extensions().get::<OriginalUri>().map_or(req.uri().path(), |u| u.path()).to_string();
    let res = next.run(req).await;
    let Some(detail) = res.extensions().get::<ErrorDetail>().cloned() else { return res };
    let user_id = res.extensions().get::<Caller>().map(|c| c.0);
    let db = state.db.clone();
    tokio::spawn(async move {
        let message: Arc<str> = detail.message;
        let saved = error_log::ActiveModel {
            level: Set(detail.level.to_owned()),
            message: Set(message.chars().take(MAX_MESSAGE).collect()),
            method: Set(method),
            path: Set(path),
            user_id: Set(user_id),
            resolved: Set(false),
            note: Set(None),
            resolved_at: Set(None),
            created_at: Set(Utc::now().into()),
            ..Default::default()
        }
        .insert(&db)
        .await;
        if let Err(e) = saved {
            tracing::warn!(error = %e, "could not record the error");
        }
    });
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panics_become_generic_500s_that_keep_the_message() {
        let res = panic_response(Box::new(String::from("index out of bounds")));
        assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let detail = res.extensions().get::<ErrorDetail>().unwrap();
        assert_eq!((detail.level, &*detail.message), ("panic", "index out of bounds"));
        let res = panic_response(Box::new("static message"));
        assert_eq!(&*res.extensions().get::<ErrorDetail>().unwrap().message, "static message");
    }
}
