use crate::{
    api::{
        ApiState,
        query::{Search, is_code, parse_search, validation},
        snapshot::{SnapshotData, resolve},
    },
    cache::Lifetime,
    response::ApiError,
};

use super::{
    dto::{
        CurrentProvince, CurrentTree, Detail, DistrictBranch, HistoricalProvince, HistoricalTree,
        ListQuery, Unit, UnitList,
    },
    model::{Filter, Sort},
    repository,
};

#[derive(Clone, Copy)]
enum Catalog {
    Historical,
    Current,
}

impl Catalog {
    fn includes_districts(self) -> bool {
        matches!(self, Self::Historical)
    }

    fn has_type(self, key: &str) -> bool {
        match key {
            "province" | "central_city" | "ward" | "commune" => true,
            "district" | "urban_district" | "town" | "provincial_city" | "municipal_city"
            | "township" => self.includes_districts(),
            "special_zone" => !self.includes_districts(),
            _ => false,
        }
    }

    fn filter(self, query: &ListQuery, level: i16) -> Result<Filter<'_>, ApiError> {
        let historical = self.includes_districts();
        let ward_level = if historical { 3 } else { 2 };
        let parent_code = query.parent_code.as_deref();
        if let Some(code) = parent_code {
            if level != ward_level {
                return Err(ApiError::bad_request());
            }
            if !(is_code(code, 2) || historical && is_code(code, 3)) {
                return Err(validation(
                    "parent_code",
                    if historical {
                        "Use a 2-digit province code or a 3-digit district code"
                    } else {
                        "Use a 2-digit province code"
                    },
                ));
            }
        }
        // Historical district/ward lists also accept the compatibility level 1.
        if query
            .level
            .is_some_and(|value| value != level && !(historical && value == 1))
        {
            return Err(validation("level", "Level must match the endpoint"));
        }
        let type_key = query.type_key.as_deref();
        if type_key.is_some_and(|key| !self.has_type(key)) {
            return Err(validation(
                "type",
                "Use a type key from the administrative catalog",
            ));
        }
        let sort = match query.sort.as_deref() {
            None | Some("code") => Sort::Code,
            Some("name") => Sort::Name,
            _ => return Err(validation("sort", "Use code or name")),
        };
        Ok(Filter {
            level,
            parent_code,
            type_key,
            search: parse_search(query.q.as_deref(), historical)?,
            sort,
        })
    }

    fn validate_detail_code(self, code: &str, level: i16) -> Result<(), ApiError> {
        let (width, message) = match level {
            1 => (2, "Use a 2-digit province code"),
            2 if self.includes_districts() => (3, "Use a 3-digit district code"),
            _ => (5, "Use a 5-digit ward code"),
        };
        if !is_code(code, width) {
            return Err(validation("code", message));
        }
        Ok(())
    }
}

pub(super) async fn historical_tree(state: &ApiState) -> Result<HistoricalTree, ApiError> {
    let mut provinces: Vec<HistoricalProvince> = Vec::new();
    for unit in repository::historical_tree_rows(&state.pool).await? {
        match unit.level {
            1 => provinces.push(HistoricalProvince {
                unit,
                districts: Vec::new(),
            }),
            2 => provinces
                .last_mut()
                .expect("province precedes its districts")
                .districts
                .push(DistrictBranch {
                    unit,
                    wards: Vec::new(),
                }),
            // Parent foreign keys and the sort order put each branch before its children.
            _ => provinces
                .last_mut()
                .and_then(|province| province.districts.last_mut())
                .expect("district precedes its wards")
                .wards
                .push(unit),
        }
    }
    Ok(HistoricalTree { provinces })
}

pub(super) async fn historical_list(
    state: &ApiState,
    query: &ListQuery,
    level: i16,
) -> Result<UnitList, ApiError> {
    let filter = Catalog::Historical.filter(query, level)?;
    let items = repository::historical_list(&state.pool, &filter).await?;
    Ok(UnitList { items })
}

pub(super) async fn historical_detail(
    state: &ApiState,
    code: &str,
    level: i16,
) -> Result<Unit, ApiError> {
    Catalog::Historical.validate_detail_code(code, level)?;
    repository::historical_detail(&state.pool, level, code)
        .await?
        .ok_or_else(ApiError::not_found)
}

pub(super) async fn current_tree(state: &ApiState) -> Result<SnapshotData<CurrentTree>, ApiError> {
    let snapshot = resolve(state).await?;
    let mut provinces: Vec<CurrentProvince> = Vec::new();
    for unit in repository::current_tree_rows(&state.pool, snapshot.id).await? {
        if unit.level == 1 {
            provinces.push(CurrentProvince {
                unit,
                wards: Vec::new(),
            });
        } else {
            let province = provinces.last_mut().expect("province precedes its wards");
            province.wards.push(unit);
        }
    }
    Ok(snapshot.attach(CurrentTree { provinces }))
}

pub(super) async fn current_list(
    state: &ApiState,
    query: &ListQuery,
    level: i16,
) -> Result<SnapshotData<UnitList>, ApiError> {
    let filter = Catalog::Current.filter(query, level)?;
    let snapshot = resolve(state).await?;
    // Substring searches have high cardinality and little reuse.
    let lifetime = match filter.search {
        Some(Search::Name(_)) => None,
        Some(Search::Code(_)) => Some(Lifetime::Lookup),
        None if level == 1 => Some(Lifetime::Unit),
        None => Some(Lifetime::List),
    };
    let key = lifetime.map(|ttl| snapshot.cache_key("unit-list", &filter, ttl));
    let data = state
        .cache
        .load(key, async {
            let items = repository::current_list(&state.pool, snapshot.id, &filter).await?;
            Ok::<_, ApiError>(UnitList { items })
        })
        .await?;
    Ok(snapshot.attach(data))
}

pub(super) async fn current_detail(
    state: &ApiState,
    code: &str,
    level: i16,
) -> Result<SnapshotData<Detail>, ApiError> {
    Catalog::Current.validate_detail_code(code, level)?;
    let snapshot = resolve(state).await?;
    let key = snapshot.cache_key("unit", code, Lifetime::Unit);
    let data = state
        .cache
        .load(Some(key), async {
            repository::current_detail(&state.pool, snapshot.id, level, code)
                .await?
                .ok_or_else(ApiError::not_found)
        })
        .await?;
    Ok(snapshot.attach(data))
}
