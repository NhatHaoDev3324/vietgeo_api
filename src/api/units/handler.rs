use axum::{Json, extract::State};

use crate::{
    api::ApiState,
    response::{ApiError, ApiPath, ApiQuery},
};

use super::{
    dto::{CurrentProvince, CurrentUnit, HistoricalProvince, HistoricalUnit, ListQuery, NoQuery},
    service,
};

pub(super) async fn historical_tree(
    State(state): State<ApiState>,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> Result<Json<Vec<HistoricalProvince>>, ApiError> {
    service::historical_tree(&state).await.map(Json)
}

pub(super) async fn historical_list<const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<Json<Vec<HistoricalUnit>>, ApiError> {
    service::historical_list(&state, &query, LEVEL)
        .await
        .map(Json)
}

pub(super) async fn historical_detail<const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> Result<Json<[HistoricalUnit; 1]>, ApiError> {
    service::historical_detail(&state, &code, LEVEL)
        .await
        .map(|unit| Json([unit]))
}

pub(super) async fn current_tree(
    State(state): State<ApiState>,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> Result<Json<Vec<CurrentProvince>>, ApiError> {
    service::current_tree(&state).await.map(Json)
}

pub(super) async fn current_list<const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<Json<Vec<CurrentUnit>>, ApiError> {
    service::current_list(&state, &query, LEVEL).await.map(Json)
}

pub(super) async fn current_detail<const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> Result<Json<[CurrentUnit; 1]>, ApiError> {
    service::current_detail(&state, &code, LEVEL)
        .await
        .map(|unit| Json([unit]))
}
