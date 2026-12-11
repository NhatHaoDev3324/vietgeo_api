mod datasets;
mod documentation;
mod health;
mod history;
mod query;
mod search_sql;
mod snapshot;
mod units;

use axum::{Router, routing::get};
use sqlx::PgPool;

use crate::{
    cache::Cache,
    response::{ApiError, ApiResponse},
};

#[derive(Clone)]
struct ApiState {
    pool: PgPool,
    cache: Cache,
}

pub(crate) fn router(pool: PgPool, cache: Cache) -> Router {
    let v1 = Router::new()
        .merge(units::routes())
        .merge(history::routes())
        .merge(datasets::routes());

    Router::new()
        .route(
            "/",
            get(|| async { ApiResponse::success("Hello Rust Backend!") }),
        )
        .merge(health::routes())
        .nest("/api/v1", v1)
        .with_state(ApiState { pool, cache })
        .merge(documentation::routes())
        .method_not_allowed_fallback(|| async { ApiError::method_not_allowed() })
        .fallback(|| async { ApiError::not_found() })
}
