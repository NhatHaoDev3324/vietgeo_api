use axum::extract::State;

use crate::{
    api::{ApiState, snapshot::SnapshotData},
    response::{ApiPath, ApiQuery, ApiResponse, ApiResult},
};

use super::{
    dto::{CurrentTree, Detail, HistoricalTree, ListQuery, NoQuery, Unit, UnitList},
    service,
};

pub(super) async fn historical_tree(
    State(state): State<ApiState>,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> ApiResult<HistoricalTree> {
    service::historical_tree(&state)
        .await
        .map(ApiResponse::success)
}

pub(super) async fn historical_list<const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> ApiResult<UnitList> {
    service::historical_list(&state, &query, LEVEL)
        .await
        .map(ApiResponse::success)
}

pub(super) async fn historical_detail<const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> ApiResult<Unit> {
    service::historical_detail(&state, &code, LEVEL)
        .await
        .map(ApiResponse::success)
}

pub(super) async fn current_tree(
    State(state): State<ApiState>,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> ApiResult<SnapshotData<CurrentTree>> {
    service::current_tree(&state)
        .await
        .map(ApiResponse::success)
}

pub(super) async fn current_list<const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> ApiResult<SnapshotData<UnitList>> {
    service::current_list(&state, &query, LEVEL)
        .await
        .map(ApiResponse::success)
}

pub(super) async fn current_detail<const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> ApiResult<SnapshotData<Detail>> {
    service::current_detail(&state, &code, LEVEL)
        .await
        .map(ApiResponse::success)
}
