mod app_check;
mod catalog;
mod convert;
mod documentation;
pub mod extractors;
mod v1;
mod v2;

use std::sync::Arc;

use axum::Router;
use sqlx::PgPool;

use crate::response::ApiError;

pub(crate) use catalog::cache::CatalogCache;
pub(crate) use catalog::snapshot::SnapshotStore;
pub(crate) use convert::{CONVERSION_STATUS_HEADER, is_conversion_path};

#[derive(Clone)]
struct ApiState {
    pool: PgPool,
    cache: Arc<CatalogCache>,
    snapshots: Arc<SnapshotStore>,
}

pub(crate) fn router(
    pool: PgPool,
    cache: Arc<CatalogCache>,
    snapshots: Arc<SnapshotStore>,
) -> Router {
    Router::new()
        .merge(app_check::routes())
        .merge(v1::routes())
        .merge(v2::routes())
        .merge(convert::routes())
        .with_state(ApiState {
            pool,
            cache,
            snapshots,
        })
        .merge(documentation::routes())
        .method_not_allowed_fallback(|| async { ApiError::method_not_allowed() })
        .fallback(|| async { ApiError::not_found() })
}
