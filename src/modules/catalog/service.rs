use std::sync::Arc;

use serde::Serialize;
use sqlx::PgPool;

use crate::{modules::ApiState, response::ApiError};

use super::{
    cache_metrics::Slot,
    dto::{CatalogJson, ListQuery},
    model::{Catalog, Locale, UnitRow},
    query::DetailValue,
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

pub(super) async fn list(
    state: &ApiState,
    catalog: Catalog,
    query: &ListQuery,
    level: i16,
    get: bool,
) -> Result<CatalogJson, ApiError> {
    let filter = catalog.filter(query, level)?;
    if let Some(snapshot) = snapshot(state, catalog, filter.locale).await? {
        require_available(catalog, &snapshot)?;
        let slot = (get
            && level == catalog.ward_level()
            && filter.locale == Locale::Vn
            && filter.is_default())
        .then_some(match catalog {
            Catalog::Historical => Slot::HistoricalWard,
            Catalog::Current => Slot::CurrentWard,
        });
        let key = ResponseKey::List {
            get,
            level,
            parent_code: filter.parent_code.map(str::to_owned),
            type_key: filter.type_key.map(str::to_owned),
            slug: filter.slug.map(str::to_owned),
            sort: filter.sort,
        };
        return cached_json(state, &snapshot, key, slot, || Ok(snapshot.list(&filter)));
    }
    match catalog {
        Catalog::Historical => {
            CatalogJson::encode(v1::repository::list(&state.pool, &filter).await?)
        }
        Catalog::Current => {
            let rows = v2::repository::list(&state.pool, &filter).await?;
            if matches!(rows.as_slice(), [None]) {
                return Err(ApiError::dataset_unavailable());
            }
            CatalogJson::encode(rows.into_iter().flatten().collect::<Vec<_>>())
        }
    }
}

pub(super) async fn detail(
    state: &ApiState,
    catalog: Catalog,
    value: &str,
    level: i16,
    locale: Locale,
) -> Result<CatalogJson, ApiError> {
    let detail = catalog.classify_detail(value, level)?;
    let pool = &state.pool;
    if let Some(snapshot) = snapshot(state, catalog, locale).await? {
        require_available(catalog, &snapshot)?;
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
    match detail {
        DetailValue::Code(code) => {
            let row = match catalog {
                Catalog::Historical => v1::repository::detail(pool, level, code, locale).await?,
                Catalog::Current => {
                    match v2::repository::detail(pool, level, code, locale).await? {
                        Some(Some(row)) => Some(row),
                        Some(None) => return Err(ApiError::dataset_unavailable()),
                        None => None,
                    }
                }
            };
            CatalogJson::encode([row.ok_or_else(ApiError::not_found)?])
        }
        DetailValue::Slug(slug) => {
            let rows = match catalog {
                Catalog::Historical => {
                    v1::repository::detail_by_slug(pool, level, slug, locale).await?
                }
                Catalog::Current => {
                    v2::repository::detail_by_slug(pool, level, slug, locale).await?
                }
            };
            if rows.is_empty() {
                require_current_catalog(catalog, pool).await?;
                return Err(ApiError::not_found());
            }
            CatalogJson::encode(rows)
        }
    }
}

pub(super) async fn path(
    state: &ApiState,
    catalog: Catalog,
    code: &str,
    level: i16,
    locale: Locale,
) -> Result<CatalogJson, ApiError> {
    catalog.validate_detail_code(code, level)?;
    if let Some(snapshot) = snapshot(state, catalog, locale).await? {
        require_available(catalog, &snapshot)?;
        let path = build_path(catalog, clone_rows(snapshot.path(level, code)), level)?;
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
    let pool = &state.pool;
    let rows = match catalog {
        Catalog::Historical => v1::repository::path(pool, level, code, locale).await?,
        Catalog::Current => v2::repository::path(pool, level, code, locale).await?,
    };
    if rows.is_empty() {
        require_current_catalog(catalog, pool).await?;
    }
    CatalogJson::encode([build_path(catalog, rows, level)?])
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
