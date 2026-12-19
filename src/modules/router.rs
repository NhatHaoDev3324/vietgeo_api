use std::sync::Arc;

use axum::Router;
use sqlx::PgPool;

use crate::response::ApiError;

use super::{ApiState, CacheMetrics, SnapshotStore, catalog, conversion, documentation, health};

pub(crate) fn router(
    pool: PgPool,
    cache_metrics: Arc<CacheMetrics>,
    snapshots: Arc<SnapshotStore>,
) -> Router {
    Router::new()
        .merge(health::router::routes())
        .merge(catalog::router::routes())
        .merge(conversion::router::routes())
        .with_state(ApiState {
            pool,
            cache_metrics,
            snapshots,
        })
        .merge(documentation::router::routes())
        .method_not_allowed_fallback(|| async { ApiError::method_not_allowed() })
        .fallback(|| async { ApiError::not_found() })
}
