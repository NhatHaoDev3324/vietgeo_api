use serde::Serialize;

use crate::{
    modules::{
        ApiState,
        catalog::{
            cache::{CatalogJson, Slot},
            dto::ListQuery,
            model::{Locale, UnitRow},
            query::{Catalog, DetailValue},
            snapshot::{CatalogSnapshot, Dataset, ResponseKey},
        },
    },
    response::ApiError,
};

use super::{
    dto::{Path, Province, Unit},
    model::{PROVINCE, WARD},
    repository,
};

pub(super) async fn tree(
    state: &ApiState,
    get: bool,
    locale: Locale,
) -> Result<CatalogJson, ApiError> {
    let slot = (get && locale == Locale::Vn).then_some(Slot::CurrentTree);
    if let Some(snapshot) = snapshot(state, locale).await? {
        let (json, hit) = snapshot.json(ResponseKey::Tree { get }, || {
            build_tree(
                snapshot
                    .tree_rows()
                    .into_iter()
                    .map(|(level, unit)| (level, unit.clone()))
                    .collect(),
            )
        })?;
        if let Some(slot) = slot {
            state.cache.observe(slot, hit);
        }
        return Ok(json);
    }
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
    let filter = Catalog::Current.filter(query, level)?;
    let slot = (get && level == WARD && filter.locale == Locale::Vn && filter.is_default())
        .then_some(Slot::CurrentWard);
    if let Some(snapshot) = snapshot(state, filter.locale).await? {
        if snapshot.is_empty() {
            return Err(ApiError::dataset_unavailable());
        }
        let key = ResponseKey::List {
            get,
            level,
            parent_code: filter.parent_code.map(str::to_owned),
            type_key: filter.type_key.map(str::to_owned),
            slug: filter.slug.map(str::to_owned),
            sort: filter.sort,
        };
        let (json, hit) = snapshot.json(key, || Ok(snapshot.list(&filter)))?;
        if let Some(slot) = slot {
            state.cache.observe(slot, hit);
        }
        return Ok(json);
    }
    catalog_json(state, slot, async {
        let items = repository::list(&state.pool, &filter).await?;
        if matches!(items.as_slice(), [None]) {
            return Err(ApiError::dataset_unavailable());
        }
        Ok(items
            .into_iter()
            .flatten()
            .map(Unit::from)
            .collect::<Vec<_>>())
    })
    .await
}

pub(super) async fn detail(
    state: &ApiState,
    value: &str,
    level: i16,
    locale: Locale,
) -> Result<CatalogJson, ApiError> {
    let detail = Catalog::Current.classify_detail(value, level)?;
    if let Some(snapshot) = snapshot(state, locale).await? {
        if snapshot.is_empty() {
            return Err(ApiError::dataset_unavailable());
        }
        let rows = match detail {
            DetailValue::Code(code) => snapshot.detail_code(level, code).into_iter().collect(),
            DetailValue::Slug(slug) => snapshot.detail_slug(level, slug),
        };
        if rows.is_empty() {
            return Err(ApiError::not_found());
        }
        return snapshot
            .json(
                ResponseKey::Detail {
                    level,
                    value: value.to_owned(),
                },
                || Ok(rows),
            )
            .map(|(json, _)| json);
    }
    let units = match detail {
        DetailValue::Code(code) => {
            match repository::detail(&state.pool, level, code, locale).await? {
                Some(Some(unit)) => vec![unit],
                Some(None) => return Err(ApiError::dataset_unavailable()),
                None => return Err(ApiError::not_found()),
            }
        }
        DetailValue::Slug(slug) => {
            let rows = repository::detail_by_slug(&state.pool, level, slug, locale).await?;
            if rows.is_empty() {
                if repository::generation(&state.pool).await?.is_none() {
                    return Err(ApiError::dataset_unavailable());
                }
                return Err(ApiError::not_found());
            }
            rows
        }
    };
    CatalogJson::encode(units)
}

pub(super) async fn path(
    state: &ApiState,
    code: &str,
    level: i16,
    locale: Locale,
) -> Result<CatalogJson, ApiError> {
    Catalog::Current.validate_detail_code(code, level)?;
    if let Some(snapshot) = snapshot(state, locale).await? {
        if snapshot.is_empty() {
            return Err(ApiError::dataset_unavailable());
        }
        let rows = snapshot
            .path(level, code)
            .into_iter()
            .map(|(row_level, unit)| (row_level, unit.clone()))
            .collect();
        let path = build_path(rows, level)?;
        return snapshot
            .json(
                ResponseKey::Path {
                    level,
                    code: code.to_owned(),
                },
                || Ok([path]),
            )
            .map(|(json, _)| json);
    }
    let rows = repository::path(&state.pool, level, code, locale).await?;
    if rows.is_empty() && repository::generation(&state.pool).await?.is_none() {
        return Err(ApiError::dataset_unavailable());
    }
    CatalogJson::encode([build_path(rows, level)?])
}

fn build_path(rows: Vec<(i16, UnitRow)>, level: i16) -> Result<Path, ApiError> {
    let mut province = None;
    let mut ward = None;
    for (row_level, unit) in rows {
        match row_level {
            PROVINCE if province.is_none() => province = Some(Unit::from(unit)),
            WARD if ward.is_none() && level == WARD => ward = Some(Unit::from(unit)),
            _ => return Err(ApiError::internal_server_error()),
        }
    }
    match (province, ward) {
        (Some(province), Some(ward)) => Ok(Path { province, ward }),
        _ => Err(ApiError::not_found()),
    }
}

async fn snapshot(
    state: &ApiState,
    locale: Locale,
) -> Result<Option<std::sync::Arc<CatalogSnapshot>>, ApiError> {
    state
        .snapshots
        .get(
            Dataset::Current,
            locale,
            || repository::generation(&state.pool),
            |locale| repository::snapshot_rows(&state.pool, locale),
        )
        .await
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
                wards: Vec::new(),
            }),
            WARD => provinces
                .last_mut()
                .ok_or_else(|| invalid_tree(level, "missing province"))?
                .wards
                .push(unit.into()),
            _ => return Err(invalid_tree(level, "unexpected level")),
        }
    }
    if provinces.is_empty() {
        return Err(ApiError::dataset_unavailable());
    }
    Ok(provinces)
}

fn invalid_tree(level: i16, reason: &str) -> ApiError {
    tracing::error!(
        catalog = "v2",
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
        for levels in [&[2][..], &[1, 3]] {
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
