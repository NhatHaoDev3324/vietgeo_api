//! Các kiểu dữ liệu của SDK VietGeo offline.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    Vn,
    En,
}

pub type ProvinceCode = String;
pub type DistrictCode = String;
pub type WardCode = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversionStatus {
    Mapped,
    NoMapping,
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitFields {
    pub code: String,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvinceUnit {
    pub code: ProvinceCode,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistrictUnit {
    pub code: DistrictCode,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WardUnit {
    pub code: WardCode,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvinceV1 {
    pub code: ProvinceCode,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
    pub districts: Vec<DistrictV1>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistrictV1 {
    pub code: DistrictCode,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
    pub wards: Vec<WardUnit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvinceV2 {
    pub code: ProvinceCode,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
    pub wards: Vec<WardUnit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddressPathV1 {
    pub province: ProvinceUnit,
    pub district: DistrictUnit,
    pub ward: WardUnit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddressPathV2 {
    pub province: ProvinceUnit,
    pub ward: WardUnit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistrictPathV1 {
    pub province: ProvinceUnit,
    pub district: DistrictUnit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversionAddress {
    pub province: ProvinceUnit,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district: Option<DistrictUnit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward: Option<WardUnit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversionResult {
    pub status: ConversionStatus,
    pub targets: Vec<ConversionAddress>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OldAddressRequest {
    pub province_code: ProvinceCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district_code: Option<DistrictCode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward_code: Option<WardCode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAddressRequest {
    pub province_code: ProvinceCode,
    pub ward_code: WardCode,
}
