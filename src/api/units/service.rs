use crate::{
    api::{
        ApiState,
        query::{is_code, parse_search, validation},
    },
    response::ApiError,
};

use super::{
    dto::{
        CurrentProvince, CurrentUnit, DistrictBranch, HistoricalProvince, HistoricalUnit, ListQuery,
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

pub(super) async fn historical_tree(state: &ApiState) -> Result<Vec<HistoricalProvince>, ApiError> {
    let mut provinces: Vec<HistoricalProvince> = Vec::new();
    for (level, unit) in repository::historical_tree_rows(&state.pool).await? {
        match level {
            1 => provinces.push(HistoricalProvince {
                unit: unit.into(),
                districts: Vec::new(),
            }),
            2 => provinces
                .last_mut()
                .expect("province precedes its districts")
                .districts
                .push(DistrictBranch {
                    unit: unit.into(),
                    wards: Vec::new(),
                }),
            // Parent foreign keys and the sort order put each branch before its children.
            _ => provinces
                .last_mut()
                .and_then(|province| province.districts.last_mut())
                .expect("district precedes its wards")
                .wards
                .push(unit.into()),
        }
    }
    Ok(provinces)
}

pub(super) async fn historical_list(
    state: &ApiState,
    query: &ListQuery,
    level: i16,
) -> Result<Vec<HistoricalUnit>, ApiError> {
    let filter = Catalog::Historical.filter(query, level)?;
    let items = repository::historical_list(&state.pool, &filter).await?;
    Ok(items.into_iter().map(HistoricalUnit::from).collect())
}

pub(super) async fn historical_detail(
    state: &ApiState,
    code: &str,
    level: i16,
) -> Result<HistoricalUnit, ApiError> {
    Catalog::Historical.validate_detail_code(code, level)?;
    repository::historical_detail(&state.pool, level, code)
        .await?
        .map(HistoricalUnit::from)
        .ok_or_else(ApiError::not_found)
}

pub(super) async fn current_tree(state: &ApiState) -> Result<Vec<CurrentProvince>, ApiError> {
    let mut provinces: Vec<CurrentProvince> = Vec::new();
    for (level, unit) in repository::current_tree_rows(&state.pool).await? {
        if level == 1 {
            provinces.push(CurrentProvince {
                unit: unit.into(),
                wards: Vec::new(),
            });
        } else {
            let province = provinces.last_mut().expect("province precedes its wards");
            province.wards.push(unit.into());
        }
    }
    if provinces.is_empty() {
        return Err(ApiError::dataset_unavailable());
    }
    Ok(provinces)
}

pub(super) async fn current_list(
    state: &ApiState,
    query: &ListQuery,
    level: i16,
) -> Result<Vec<CurrentUnit>, ApiError> {
    let filter = Catalog::Current.filter(query, level)?;
    let items = repository::current_list(&state.pool, &filter).await?;
    if matches!(items.as_slice(), [None]) {
        return Err(ApiError::dataset_unavailable());
    }
    Ok(items.into_iter().flatten().map(CurrentUnit::from).collect())
}

pub(super) async fn current_detail(
    state: &ApiState,
    code: &str,
    level: i16,
) -> Result<CurrentUnit, ApiError> {
    Catalog::Current.validate_detail_code(code, level)?;
    match repository::current_detail(&state.pool, level, code).await? {
        Some(Some(unit)) => Ok(unit.into()),
        Some(None) => Err(ApiError::dataset_unavailable()),
        None => Err(ApiError::not_found()),
    }
}
