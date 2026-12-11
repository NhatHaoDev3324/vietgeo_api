use axum::extract::State;

use crate::{
    api::{
        ApiState,
        query::{Page, PageRequest},
    },
    response::{ApiPath, ApiQuery, ApiResponse, ApiResult},
};

use super::{
    dto::{Changes, ChangesQuery, DetailQuery, ListQuery, Metadata},
    service,
};

pub(super) async fn list(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> ApiResult<Page<Metadata>> {
    service::list(&state.pool, PageRequest::new(query.limit, query.offset)?)
        .await
        .map(ApiResponse::success)
}

pub(super) async fn current(
    State(state): State<ApiState>,
    ApiQuery(_): ApiQuery<DetailQuery>,
) -> ApiResult<Metadata> {
    service::current(&state.pool, &state.cache)
        .await
        .map(ApiResponse::success)
}

pub(super) async fn detail(
    State(state): State<ApiState>,
    ApiPath(version): ApiPath<String>,
    ApiQuery(_): ApiQuery<DetailQuery>,
) -> ApiResult<Metadata> {
    service::detail(&state.pool, &version)
        .await
        .map(ApiResponse::success)
}

pub(super) async fn changes(
    State(state): State<ApiState>,
    ApiPath(version): ApiPath<String>,
    ApiQuery(query): ApiQuery<ChangesQuery>,
) -> ApiResult<Changes> {
    service::changes(&state.pool, version, query)
        .await
        .map(ApiResponse::success)
}
