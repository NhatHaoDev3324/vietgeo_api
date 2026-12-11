use axum::extract::State;

use crate::{
    api::{ApiState, query::Page, snapshot::SnapshotData},
    response::{ApiQuery, ApiResponse, ApiResult},
};

use super::{
    dto::{LegacyQuery, LegacyUnit, Mapping, MappingQuery},
    service,
};

pub(super) async fn legacy(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<LegacyQuery>,
) -> ApiResult<SnapshotData<Page<LegacyUnit>>> {
    service::legacy(&state.pool, &query)
        .await
        .map(ApiResponse::success)
}

pub(super) async fn mappings(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<MappingQuery>,
) -> ApiResult<SnapshotData<Page<Mapping>>> {
    service::mappings(&state.pool, &query)
        .await
        .map(ApiResponse::success)
}
