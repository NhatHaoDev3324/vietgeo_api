use crate::offline::{self, OLD, Version};
use crate::{
    AddressPathV1, ConversionResult, DistrictPathV1, DistrictUnit, DistrictV1, Locale,
    OldAddressRequest, ProvinceUnit, ProvinceV1, VietGeoResult, WardUnit,
};

pub fn tree(locale: Option<Locale>) -> Vec<ProvinceV1> {
    let locale = locale.unwrap_or(Locale::Vn);
    OLD.provinces()
        .map(|province| ProvinceV1 {
            code: province.code.clone(),
            name: province.display(locale)[0].into(),
            full_name: province.display(locale)[1].into(),
            type_label: province.display(locale)[2].into(),
            slug: province.display(locale)[3].into(),
            districts: OLD
                .children(province)
                .map(|district| DistrictV1 {
                    code: district.code.clone(),
                    name: district.display(locale)[0].into(),
                    full_name: district.display(locale)[1].into(),
                    type_label: district.display(locale)[2].into(),
                    slug: district.display(locale)[3].into(),
                    wards: OLD
                        .children(district)
                        .map(|ward| WardUnit {
                            code: ward.code.clone(),
                            name: ward.display(locale)[0].into(),
                            full_name: ward.display(locale)[1].into(),
                            type_label: ward.display(locale)[2].into(),
                            slug: ward.display(locale)[3].into(),
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect()
}

pub fn get_province(locale: Option<Locale>) -> Vec<ProvinceUnit> {
    let locale = locale.unwrap_or(Locale::Vn);
    OLD.provinces()
        .map(|row| offline::unit!(ProvinceUnit, row, locale))
        .collect()
}

pub fn get_district(province: &str, locale: Option<Locale>) -> VietGeoResult<Vec<DistrictUnit>> {
    OLD.list(province, 2, locale.unwrap_or(Locale::Vn), |row| {
        offline::unit!(DistrictUnit, row, locale.unwrap_or(Locale::Vn))
    })
}

pub fn get_ward(district: &str, locale: Option<Locale>) -> VietGeoResult<Vec<WardUnit>> {
    OLD.list(district, 3, locale.unwrap_or(Locale::Vn), |row| {
        offline::unit!(WardUnit, row, locale.unwrap_or(Locale::Vn))
    })
}

pub fn get_district_path(code: &str, locale: Option<Locale>) -> VietGeoResult<DistrictPathV1> {
    let locale = locale.unwrap_or(Locale::Vn);
    Ok(offline::old_district_path(OLD.lookup(code, 3)?, locale))
}

pub fn get_ward_path(code: &str, locale: Option<Locale>) -> VietGeoResult<AddressPathV1> {
    let locale = locale.unwrap_or(Locale::Vn);
    Ok(offline::old_ward_path(OLD.lookup(code, 5)?, locale))
}

pub fn convert_v1_to_v2(
    body: &OldAddressRequest,
    locale: Option<Locale>,
) -> VietGeoResult<ConversionResult> {
    Version::V1.convert(
        &body.province_code,
        body.district_code.as_deref(),
        body.ward_code.as_deref(),
        locale.unwrap_or(Locale::Vn),
    )
}
