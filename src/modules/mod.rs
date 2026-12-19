mod catalog;
mod conversion;
mod documentation;
pub mod extractors;
mod health;
mod router;

use std::sync::Arc;

use sqlx::PgPool;

pub(crate) use catalog::{cache_metrics::CacheMetrics, snapshot::SnapshotStore};
pub(crate) use conversion::{CONVERSION_STATUS_HEADER, is_conversion_path};
pub(crate) use router::router;

#[derive(Clone)]
struct ApiState {
    pool: PgPool,
    cache_metrics: Arc<CacheMetrics>,
    snapshots: Arc<SnapshotStore>,
}
