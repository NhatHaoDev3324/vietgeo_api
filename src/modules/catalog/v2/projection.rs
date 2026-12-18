use crate::{
    modules::catalog::model::{PROVINCE, UnitRow, V2_WARD as WARD},
    response::ApiError,
};

use super::dto::{Path, Province};

pub(in crate::modules::catalog) fn build_path(
    rows: impl IntoIterator<Item = (i16, UnitRow)>,
    level: i16,
) -> Result<Path, ApiError> {
    let mut province = None;
    let mut ward = None;
    for (row_level, unit) in rows {
        match row_level {
            PROVINCE if province.is_none() => province = Some(unit),
            WARD if ward.is_none() && level == WARD => ward = Some(unit),
            _ => return Err(ApiError::internal_server_error()),
        }
    }
    match (province, ward) {
        (Some(province), Some(ward)) => Ok(Path { province, ward }),
        _ => Err(ApiError::not_found()),
    }
}

pub(in crate::modules::catalog) fn build_tree(
    rows: impl IntoIterator<Item = (i16, UnitRow)>,
) -> Result<Vec<Province>, ApiError> {
    let mut provinces: Vec<Province> = Vec::new();
    for (level, unit) in rows {
        match level {
            PROVINCE => provinces.push(Province {
                unit,
                wards: Vec::new(),
            }),
            WARD => provinces
                .last_mut()
                .ok_or_else(|| invalid_tree(level, "missing province"))?
                .wards
                .push(unit),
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
        target: "vietgeo_api::modules::v2::service",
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
