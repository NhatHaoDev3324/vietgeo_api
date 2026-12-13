mod documentation;
mod health;
mod query;
mod search_sql;
mod units;

use std::{sync::Arc, time::Duration};

use axum::{Router, routing::get};
use sqlx::PgPool;

use crate::response::{ApiError, ApiResponse};

#[derive(Clone)]
struct ApiState {
    pool: PgPool,
    cache: Arc<units::CatalogCache>,
}

pub(crate) fn router(pool: PgPool, cache_ttl: Duration) -> Router {
    Router::new()
        .route("/", get(|| async { ApiResponse::success("VietGeo Api") }))
        .merge(health::routes())
        .merge(units::v1_routes())
        .merge(units::v2_routes())
        .with_state(ApiState {
            pool,
            cache: Arc::new(units::CatalogCache::new(cache_ttl)),
        })
        .merge(documentation::routes())
        .method_not_allowed_fallback(|| async { ApiError::method_not_allowed() })
        .fallback(|| async { ApiError::not_found() })
}
