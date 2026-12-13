mod documentation;
mod health;
mod query;
mod search_sql;
mod units;

use axum::{Router, routing::get};
use sqlx::PgPool;

use crate::response::{ApiError, ApiResponse};

#[derive(Clone)]
struct ApiState {
    pool: PgPool,
}

pub(crate) fn router(pool: PgPool) -> Router {
    Router::new()
        .route("/", get(|| async { ApiResponse::success("VietGeo Api") }))
        .merge(health::routes())
        .merge(units::v1_routes())
        .merge(units::v2_routes())
        .with_state(ApiState { pool })
        .merge(documentation::routes())
        .method_not_allowed_fallback(|| async { ApiError::method_not_allowed() })
        .fallback(|| async { ApiError::not_found() })
}
