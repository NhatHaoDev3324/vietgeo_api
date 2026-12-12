mod datasets;
mod documentation;
mod health;
mod history;
mod query;
mod search_sql;
mod snapshot;
mod units;

use std::{sync::Arc, time::Duration};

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
    active_snapshot: Option<Arc<snapshot::ActiveSnapshot>>,
}

pub(crate) fn router(pool: PgPool, cache: Cache, active_snapshot_ttl: Duration) -> Router {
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
        .merge(units::v2_routes())
        .with_state(ApiState {
            pool,
            cache,
            active_snapshot: (!active_snapshot_ttl.is_zero())
                .then(|| Arc::new(snapshot::ActiveSnapshot::new(active_snapshot_ttl))),
        })
        .merge(documentation::routes())
        .method_not_allowed_fallback(|| async { ApiError::method_not_allowed() })
        .fallback(|| async { ApiError::not_found() })
}
