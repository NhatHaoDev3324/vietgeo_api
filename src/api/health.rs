use std::time::Duration;

use axum::{Router, extract::State, routing::get};
use serde::Serialize;

use crate::response::{ApiError, ApiResponse, ApiResult};

use super::{ApiState, snapshot::repository};

pub(super) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
}

#[derive(Serialize)]
struct Status {
    status: &'static str,
    version: &'static str,
}

fn status(status: &'static str) -> ApiResponse<Status> {
    ApiResponse::success(Status {
        status,
        version: env!("CARGO_PKG_VERSION"),
    })
}

async fn health() -> ApiResponse<Status> {
    status("ok")
}

async fn ready(State(state): State<ApiState>) -> ApiResult<Status> {
    match tokio::time::timeout(Duration::from_secs(1), repository::find(&state.pool, None)).await {
        Ok(Ok(Some(_))) => Ok(status("ready")),
        Ok(Ok(None)) => Err(ApiError::not_ready()),
        Ok(Err(error)) => {
            let _ = ApiError::from(error);
            Err(ApiError::not_ready())
        }
        Err(_) => {
            tracing::warn!("PostgreSQL readiness probe timed out");
            Err(ApiError::not_ready())
        }
    }
}
