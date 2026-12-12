use axum::extract::State;

use crate::response::{ApiPath, ApiQuery, ApiResponse, ApiResult};

use super::{
    dto::{
        ChildrenQuery, Detail, DetailQuery, DivisionTree, ListQuery, Unit, UnitList,
        UnpaginatedListQuery,
    },
    service,
};
use crate::api::{ApiState, query::Page, snapshot::SnapshotData};

pub(super) async fn tree(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<DetailQuery>,
) -> ApiResult<SnapshotData<DivisionTree>> {
    service::tree(&state, query.dataset_version.as_deref())
        .await
        .map(ApiResponse::success)
}

macro_rules! level_handlers {
    ($list:ident, $detail:ident, $level:literal) => {
        pub(super) async fn $list(
            State(state): State<ApiState>,
            ApiQuery(query): ApiQuery<UnpaginatedListQuery>,
        ) -> ApiResult<SnapshotData<UnitList>> {
            service::list_at_level(&state, &query, $level)
                .await
                .map(ApiResponse::success)
        }

        pub(super) async fn $detail(
            State(state): State<ApiState>,
            ApiPath(code): ApiPath<String>,
            ApiQuery(query): ApiQuery<DetailQuery>,
        ) -> ApiResult<SnapshotData<Detail>> {
            service::detail_at_level(&state, &code, query.dataset_version.as_deref(), $level)
                .await
                .map(ApiResponse::success)
        }
    };
}

level_handlers!(provinces, province, 1);
level_handlers!(wards, ward, 2);

pub(super) async fn list(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> ApiResult<SnapshotData<Page<Unit>>> {
    service::list(&state, &query)
        .await
        .map(ApiResponse::success)
}

pub(super) async fn detail(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(query): ApiQuery<DetailQuery>,
) -> ApiResult<SnapshotData<Detail>> {
    service::detail(&state, &code, query.dataset_version.as_deref())
        .await
        .map(ApiResponse::success)
}

pub(super) async fn children(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(query): ApiQuery<ChildrenQuery>,
) -> ApiResult<SnapshotData<Page<Unit>>> {
    service::children(&state, &code, &query)
        .await
        .map(ApiResponse::success)
}
