use std::sync::Arc;

use serde::Serialize;
use sqlx::PgPool;

use crate::{modules::ApiState, response::ApiError};

use super::{
    cache_metrics::Slot,
    dto::CatalogJson,
    model::{Catalog, Locale, PROVINCE, UnitRow},
    query::LookupValue,
    snapshot::{CatalogSnapshot, ResponseKey},
    v1, v2,
};

#[derive(Serialize)]
#[serde(untagged)]
enum Tree {
    Historical(Vec<v1::dto::Province>),
    Current(Vec<v2::dto::Province>),
}

#[derive(Serialize)]
#[serde(untagged)]
enum AddressPath {
    Historical(v1::dto::Path),
    Current(v2::dto::Path),
}

pub(super) async fn tree(
    state: &ApiState,
    catalog: Catalog,
    get: bool,
    locale: Locale,
) -> Result<CatalogJson, ApiError> {
    if let Some(snapshot) = snapshot(state, catalog, locale).await? {
        let slot = (get && locale == Locale::Vn).then_some(match catalog {
            Catalog::Historical => Slot::HistoricalTree,
            Catalog::Current => Slot::CurrentTree,
        });
        return cached_json(state, &snapshot, ResponseKey::Tree { get }, slot, || {
            build_tree(catalog, clone_rows(snapshot.tree_rows()))
        });
    }
    let rows = match catalog {
        Catalog::Historical => v1::repository::tree_rows(&state.pool, locale).await?,
        Catalog::Current => v2::repository::tree_rows(&state.pool, locale).await?,
    };
    CatalogJson::encode(build_tree(catalog, rows)?)
}

pub(super) async fn provinces(
    state: &ApiState,
    catalog: Catalog,
    locale: Locale,
) -> Result<CatalogJson, ApiError> {
    if let Some(snapshot) = snapshot(state, catalog, locale).await? {
        require_available(catalog, &snapshot)?;
        return snapshot
            .json(ResponseKey::Provinces, || {
                Ok(snapshot
                    .tree_rows()
                    .filter_map(|(level, unit)| (level == PROVINCE).then_some(unit))
                    .collect::<Vec<_>>())
            })
            .map(|(json, _)| json);
    }
    let rows = match catalog {
        Catalog::Historical => v1::repository::provinces(&state.pool, locale).await?,
        Catalog::Current => v2::repository::provinces(&state.pool, locale).await?,
    };
    if catalog == Catalog::Current && rows.is_empty() {
        return Err(ApiError::dataset_unavailable());
    }
    CatalogJson::encode(rows)
}

pub(super) async fn children(
    state: &ApiState,
    catalog: Catalog,
    value: &str,
    parent_level: i16,
    child_level: i16,
    locale: Locale,
) -> Result<CatalogJson, ApiError> {
    let lookup = catalog.classify_lookup(value, parent_level)?;
    if let Some(snapshot) = snapshot(state, catalog, locale).await? {
        require_available(catalog, &snapshot)?;
        return snapshot
            .json(
                ResponseKey::Children {
                    level: parent_level,
                    value: value.to_owned(),
                },
                || {
                    match lookup {
                        LookupValue::Code(code) => snapshot.children_code(parent_level, code),
                        LookupValue::Slug(slug) => snapshot.children_slug(parent_level, slug),
                    }
                    .ok_or_else(ApiError::not_found)
                },
            )
            .map(|(json, _)| json);
    }
    let pool = &state.pool;
    let rows = match (catalog, lookup) {
        (Catalog::Historical, LookupValue::Code(code)) => {
            v1::repository::children_by_code(pool, parent_level, child_level, code, locale).await?
        }
        (Catalog::Historical, LookupValue::Slug(slug)) => {
            v1::repository::children_by_slug(pool, parent_level, child_level, slug, locale).await?
        }
        (Catalog::Current, lookup) => {
            v2::repository::children(pool, parent_level, child_level, lookup, locale).await?
        }
    };
    let Some(rows) = rows else {
        require_current_catalog(catalog, pool).await?;
        return Err(ApiError::not_found());
    };
    CatalogJson::encode(rows)
}

pub(super) async fn path(
    state: &ApiState,
    catalog: Catalog,
    code: &str,
    level: i16,
    locale: Locale,
) -> Result<CatalogJson, ApiError> {
    catalog.validate_code(code, level)?;
    if let Some(snapshot) = snapshot(state, catalog, locale).await? {
        require_available(catalog, &snapshot)?;
        let path = build_path(catalog, clone_rows(snapshot.path(level, code)), level)?;
        return snapshot
            .json(
                ResponseKey::Path {
                    level,
                    code: code.to_owned(),
                },
                || Ok(path),
            )
            .map(|(json, _)| json);
    }
    let pool = &state.pool;
    let rows = match catalog {
        Catalog::Historical => v1::repository::path(pool, level, code, locale).await?,
        Catalog::Current => v2::repository::path(pool, level, code, locale).await?,
    };
    if rows.is_empty() {
        require_current_catalog(catalog, pool).await?;
    }
    CatalogJson::encode(build_path(catalog, rows, level)?)
}

fn require_available(catalog: Catalog, snapshot: &CatalogSnapshot) -> Result<(), ApiError> {
    if catalog == Catalog::Current && snapshot.is_empty() {
        return Err(ApiError::dataset_unavailable());
    }
    Ok(())
}

async fn require_current_catalog(catalog: Catalog, pool: &PgPool) -> Result<(), ApiError> {
    if catalog == Catalog::Current && v2::repository::generation(pool).await?.is_none() {
        return Err(ApiError::dataset_unavailable());
    }
    Ok(())
}

async fn snapshot(
    state: &ApiState,
    catalog: Catalog,
    locale: Locale,
) -> Result<Option<Arc<CatalogSnapshot>>, ApiError> {
    let pool = &state.pool;
    state
        .snapshots
        .get(
            catalog,
            locale,
            || async {
                match catalog {
                    Catalog::Historical => v1::repository::generation(pool).await,
                    Catalog::Current => v2::repository::generation(pool).await,
                }
            },
            |locale| async move {
                match catalog {
                    Catalog::Historical => v1::repository::snapshot_rows(pool, locale).await,
                    Catalog::Current => v2::repository::snapshot_rows(pool, locale).await,
                }
            },
        )
        .await
}

fn cached_json<T: Serialize>(
    state: &ApiState,
    snapshot: &CatalogSnapshot,
    key: ResponseKey,
    slot: Option<Slot>,
    load: impl FnOnce() -> Result<T, ApiError>,
) -> Result<CatalogJson, ApiError> {
    let (json, hit) = snapshot.json(key, load)?;
    if let Some(slot) = slot {
        state.cache_metrics.observe(slot, hit);
    }
    Ok(json)
}

fn clone_rows<'a>(
    rows: impl IntoIterator<Item = (i16, &'a UnitRow)>,
) -> impl Iterator<Item = (i16, UnitRow)> {
    rows.into_iter().map(|(level, row)| (level, row.clone()))
}

fn build_tree(
    catalog: Catalog,
    rows: impl IntoIterator<Item = (i16, UnitRow)>,
) -> Result<Tree, ApiError> {
    match catalog {
        Catalog::Historical => v1::projection::build_tree(rows).map(Tree::Historical),
        Catalog::Current => v2::projection::build_tree(rows).map(Tree::Current),
    }
}

fn build_path(
    catalog: Catalog,
    rows: impl IntoIterator<Item = (i16, UnitRow)>,
    level: i16,
) -> Result<AddressPath, ApiError> {
    match catalog {
        Catalog::Historical => v1::projection::build_path(rows, level).map(AddressPath::Historical),
        Catalog::Current => v2::projection::build_path(rows, level).map(AddressPath::Current),
    }
}
