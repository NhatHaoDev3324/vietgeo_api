use crate::offline::{self, Version};
use crate::{
    AddressPathV2, ConversionResult, Locale, NewAddressRequest, ProvinceUnit, ProvinceV2,
    VietGeoResult, WardUnit,
};

pub fn tree(locale: Option<Locale>) -> Vec<ProvinceV2> {
    let locale = locale.unwrap_or(Locale::Vn);
    offline::CURRENT
        .provinces()
        .map(|province| ProvinceV2 {
            code: province.code.clone(),
            name: province.display(locale)[0].into(),
            full_name: province.display(locale)[1].into(),
            type_label: province.display(locale)[2].into(),
            slug: province.display(locale)[3].into(),
            wards: offline::CURRENT
                .children(province)
                .map(|ward| offline::unit!(WardUnit, ward, locale))
                .collect(),
        })
        .collect()
}

pub fn get_province(locale: Option<Locale>) -> Vec<ProvinceUnit> {
    let locale = locale.unwrap_or(Locale::Vn);
    offline::CURRENT
        .provinces()
        .map(|row| offline::unit!(ProvinceUnit, row, locale))
        .collect()
}

pub fn get_ward(province: &str, locale: Option<Locale>) -> VietGeoResult<Vec<WardUnit>> {
    let locale = locale.unwrap_or(Locale::Vn);
    offline::CURRENT.list(province, 2, locale, |row| {
        offline::unit!(WardUnit, row, locale)
    })
}

pub fn get_ward_path(code: &str, locale: Option<Locale>) -> VietGeoResult<AddressPathV2> {
    let locale = locale.unwrap_or(Locale::Vn);
    Ok(offline::current_ward_path(
        offline::CURRENT.lookup(code, 5)?,
        locale,
    ))
}

pub fn convert_v2_to_v1(
    body: &NewAddressRequest,
    locale: Option<Locale>,
) -> VietGeoResult<ConversionResult> {
    Version::V2.convert(
        &body.province_code,
        None,
        Some(&body.ward_code),
        locale.unwrap_or(Locale::Vn),
    )
}
