use axum::extract::State;

use crate::response::{ApiPath, ApiQuery, ApiResponse, ApiResult};

use super::{
    dto::{ChildrenQuery, Detail, DetailQuery, ListQuery, Unit},
    service,
};
use crate::api::{ApiState, query::Page, snapshot::SnapshotData};

pub(super) async fn list(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> ApiResult<SnapshotData<Page<Unit>>> {
    service::list(&state.pool, &state.cache, &query)
        .await
        .map(ApiResponse::success)
}

pub(super) async fn detail(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(query): ApiQuery<DetailQuery>,
) -> ApiResult<SnapshotData<Detail>> {
    service::detail(
        &state.pool,
        &state.cache,
        &code,
        query.dataset_version.as_deref(),
    )
    .await
    .map(ApiResponse::success)
}

pub(super) async fn children(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(query): ApiQuery<ChildrenQuery>,
) -> ApiResult<SnapshotData<Page<Unit>>> {
    service::children(&state.pool, &state.cache, &code, &query)
        .await
        .map(ApiResponse::success)
}
