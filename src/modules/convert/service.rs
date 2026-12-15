use sqlx::PgPool;

use crate::{
    modules::catalog::{model::Locale, query::is_code},
    response::{ApiError, ValidationErrors},
};

use super::{
    dto::{AddressRequest, Conversion, Status},
    repository,
};

#[derive(Clone, Copy)]
pub(super) enum Direction {
    OldToNew,
    NewToOld,
}

impl Direction {
    pub(super) fn source_catalog(self) -> i16 {
        match self {
            Self::OldToNew => 1,
            Self::NewToOld => 2,
        }
    }
}

pub(super) async fn convert(
    pool: &PgPool,
    direction: Direction,
    body: AddressRequest,
    locale: Locale,
) -> Result<Conversion, ApiError> {
    let province = body.province_code.as_deref().unwrap_or_default();
    let district = body.district_code.as_deref();
    let ward = body.ward_code.as_deref();
    let mut errors = ValidationErrors::default();
    if !is_code(province, 2) {
        errors.add("province_code", "Use a 2-digit province code");
    }
    if district.is_some_and(|code| !is_code(code, 3)) {
        errors.add("district_code", "Use a 3-digit district code");
    }
    if ward.is_some_and(|code| !is_code(code, 5))
        || ward.is_none() && matches!(direction, Direction::NewToOld)
    {
        errors.add("ward_code", "Use a 5-digit ward code");
    }
    if !errors.is_empty() {
        return Err(ApiError::validation_error(errors));
    }

    let code = ward.or(district).unwrap_or(province);
    let result = repository::lookup(pool, direction, code, province, district, locale).await?;
    if !result.catalogs_loaded {
        return Err(ApiError::dataset_unavailable());
    }
    if !result.province_exists || !result.district_exists {
        return Err(ApiError::not_found());
    }
    // Source address is only validated here; gateway response returns targets only.
    result.source.ok_or_else(ApiError::not_found)?;
    if result.district_in_province == Some(false) {
        errors.add(
            "district_code",
            "District does not belong to the specified province",
        );
    }
    if ward.is_some() {
        if result.source_province.as_deref() != Some(province) {
            errors.add(
                "ward_code",
                "Ward does not belong to the specified province",
            );
        } else if district.is_some() && district != result.source_district.as_deref() {
            errors.add(
                "ward_code",
                "Ward does not belong to the specified district",
            );
        }
    }
    if !errors.is_empty() {
        return Err(ApiError::validation_error(errors));
    }

    let status = if result.incomplete {
        Status::Incomplete
    } else if result.targets.is_empty() {
        Status::NoMapping
    } else {
        Status::Mapped
    };
    Ok(Conversion {
        status,
        targets: result.targets,
    })
}
