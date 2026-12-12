use std::time::Duration;

use axum::{Router, extract::State, routing::get};
use serde::Serialize;

use crate::response::{ApiError, ApiResponse, ApiResult};

use super::ApiState;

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
    // Both catalogs are populated atomically. Their lowest-level rows also
    // prove that the parent levels exist via the foreign keys.
    let catalogs_ready = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM dataset_state s
            JOIN administrative_units u ON u.dataset_version_id = s.active_dataset_version_id
            WHERE s.singleton AND u.level = 2
         ) AND EXISTS (SELECT 1 FROM public.pre_merge_units WHERE level = 3)",
    )
    .fetch_one(&state.pool);
    match tokio::time::timeout(Duration::from_secs(1), catalogs_ready).await {
        Ok(Ok(true)) => Ok(status("ready")),
        Ok(Ok(false)) => Err(ApiError::not_ready()),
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
