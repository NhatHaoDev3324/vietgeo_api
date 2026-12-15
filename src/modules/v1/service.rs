use serde::Serialize;

use crate::{
    modules::{
        ApiState,
        catalog::{
            cache::{CatalogJson, Slot},
            dto::ListQuery,
            model::{Locale, UnitRow},
            query::Catalog,
        },
    },
    response::ApiError,
};

use super::{
    dto::{District, Province, Unit},
    model::{DISTRICT, PROVINCE, WARD},
    repository,
};

pub(super) async fn tree(
    state: &ApiState,
    get: bool,
    locale: Locale,
) -> Result<CatalogJson, ApiError> {
    let slot = (get && locale == Locale::Vn).then_some(Slot::HistoricalTree);
    catalog_json(state, slot, async {
        build_tree(repository::tree_rows(&state.pool, locale).await?)
    })
    .await
}

pub(super) async fn list(
    state: &ApiState,
    query: &ListQuery,
    level: i16,
    get: bool,
) -> Result<CatalogJson, ApiError> {
    let filter = Catalog::Historical.filter(query, level)?;
    let slot = (get && level == WARD && filter.locale == Locale::Vn && filter.is_default())
        .then_some(Slot::HistoricalWard);
    catalog_json(state, slot, async {
        let items = repository::list(&state.pool, &filter).await?;
        Ok(items.into_iter().map(Unit::from).collect::<Vec<_>>())
    })
    .await
}

pub(super) async fn detail(
    state: &ApiState,
    code: &str,
    level: i16,
    locale: Locale,
) -> Result<Unit, ApiError> {
    Catalog::Historical.validate_detail_code(code, level)?;
    repository::detail(&state.pool, level, code, locale)
        .await?
        .map(Unit::from)
        .ok_or_else(ApiError::not_found)
}

async fn catalog_json<T: Serialize>(
    state: &ApiState,
    slot: Option<Slot>,
    load: impl Future<Output = Result<T, ApiError>>,
) -> Result<CatalogJson, ApiError> {
    state
        .cache
        .get(
            slot,
            |_| async { Ok(repository::generation(&state.pool).await?) },
            load,
        )
        .await
}

fn build_tree(rows: Vec<(i16, UnitRow)>) -> Result<Vec<Province>, ApiError> {
    let mut provinces: Vec<Province> = Vec::new();
    for (level, unit) in rows {
        match level {
            PROVINCE => provinces.push(Province {
                unit: unit.into(),
                districts: Vec::new(),
            }),
            DISTRICT => provinces
                .last_mut()
                .ok_or_else(|| invalid_tree(level, "missing province"))?
                .districts
                .push(District {
                    unit: unit.into(),
                    wards: Vec::new(),
                }),
            WARD => provinces
                .last_mut()
                .and_then(|province| province.districts.last_mut())
                .ok_or_else(|| invalid_tree(level, "missing district"))?
                .wards
                .push(unit.into()),
            _ => return Err(invalid_tree(level, "unexpected level")),
        }
    }
    Ok(provinces)
}

fn invalid_tree(level: i16, reason: &str) -> ApiError {
    tracing::error!(
        catalog = "v1",
        level,
        reason,
        "invalid catalog tree row order"
    );
    ApiError::internal_server_error()
}

#[cfg(test)]
mod tests {
    use axum::{http::StatusCode, response::IntoResponse};

    use crate::modules::catalog::model::test_tree_rows;

    use super::build_tree;

    #[test]
    fn corrupt_tree_rows_return_an_internal_error() {
        for levels in [&[2][..], &[1, 3], &[1, 2, 1, 3], &[1, 2, 4]] {
            assert_eq!(
                build_tree(test_tree_rows(levels))
                    .err()
                    .unwrap()
                    .into_response()
                    .status(),
                StatusCode::INTERNAL_SERVER_ERROR
            );
        }
    }
}
