//! Type definitions for VietGeo Public API.
//!
//! These types mirror the OpenAPI specification at `openapi/vietgeo.openapi.yaml`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const DEFAULT_BASE_URL: &str = "https://api.vietgeo.vn";
const DEFAULT_TIMEOUT_SECS: u64 = 10;

/// Locale for localized responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    Vn,
    En,
}

/// Mã tỉnh 2 chữ số ASCII, giữ số 0 đầu.
pub type ProvinceCode = String;

/// Mã huyện 3 chữ số ASCII, giữ số 0 đầu.
pub type DistrictCode = String;

/// Mã cấp xã 5 chữ số ASCII, giữ số 0 đầu.
pub type WardCode = String;

/**
 * Trạng thái chuyển đổi địa chỉ.
 * - Mapped: có quan hệ đối chiếu đầy đủ
 * - NoMapping: không có chứng cứ
 * - Incomplete: có căn cứ nhưng một phần kết quả không thể xác minh
 */
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversionStatus {
    Mapped,
    NoMapping,
    Incomplete,
}

/// Trường cơ bản của một đơn vị hành chính.
/// `type` là nhãn đã bản địa hóa (ví dụ "Phường"), không phải khóa kỹ thuật ("ward").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitFields {
    pub code: String,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
}

impl UnitFields {
    pub fn code(&self) -> &str {
        &self.code
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn full_name(&self) -> &str {
        &self.full_name
    }
    pub fn type_label(&self) -> &str {
        &self.type_label
    }
    pub fn slug(&self) -> &str {
        &self.slug
    }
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

/// Nhánh tỉnh v1: tỉnh → huyện → xã.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvinceBranchV1 {
    pub code: ProvinceCode,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
    pub districts: Vec<DistrictBranchV1>,
}

/// Nhánh huyện v1: huyện → xã.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistrictBranchV1 {
    pub code: DistrictCode,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
    pub wards: Vec<WardUnit>,
}

/// Nhánh tỉnh v2: tỉnh → xã.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvinceBranchV2 {
    pub code: ProvinceCode,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
    pub wards: Vec<WardUnit>,
}

/// Chuỗi tổ tiên cấp huyện v1: { province, district, ward? }.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddressPathV1 {
    pub province: ProvinceUnit,
    pub district: DistrictUnit,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward: Option<WardUnit>,
}

/// Chuỗi tổ tiên cấp xã v2: { province, ward }.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddressPathV2 {
    pub province: ProvinceUnit,
    pub ward: WardUnit,
}

/// Địa chỉ đích trong kết quả chuyển đổi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversionAddress {
    pub province: ProvinceUnit,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district: Option<DistrictUnit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward: Option<WardUnit>,
}

/// Yêu cầu chuyển đổi v1 → v2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OldAddressRequest {
    pub province_code: ProvinceCode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district_code: Option<DistrictCode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward_code: Option<WardCode>,
}

/// Yêu cầu chuyển đổi v2 → v1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAddressRequest {
    pub province_code: ProvinceCode,
    pub ward_code: WardCode,
}

/// Envelope lỗi chuẩn của VietGeo API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorEnvelope {
    pub success: bool,
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<BTreeMap<String, Vec<String>>>,
}

/// Thành công envelope (dùng cho /, /health, /ready).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuccessEnvelope<T> {
    pub success: bool,
    pub code: String,
    pub message: String,
    pub data: T,
}

/// Response của /health.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
}

/// Response của /ready.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadyResponse {
    pub status: String,
    pub version: String,
}

/// Response của /.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeResponse {
    pub data: String,
}

/// Phiên bản dữ liệu được hỗ trợ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApiVersion {
    V1,
    V2,
}

/// Cây tỉnh được bao bọc với phiên bản, tránh union type khó xử lý.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProvinceTree {
    V1(Vec<ProvinceBranchV1>),
    V2(Vec<ProvinceBranchV2>),
}

/// Kết quả lấy cấp con (huyện V1 / xã V2), bao bọc phiên bản.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChildrenResult {
    V1(Vec<DistrictBranchV1>),
    V2(Vec<WardUnit>),
}

/// Chuỗi tổ tiên cấp huyện v1 (dùng cho district_path endpoint).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DistrictPathV1 {
    pub province: ProvinceUnit,
    pub district: DistrictUnit,
}

/// Kết quả tìm kiếm địa giới (trả về từ geo.search).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitMatch {
    pub code: String,
    pub name: String,
    pub full_name: String,
    pub type_label: String,
    pub slug: String,
    pub level: String,
    pub version: ApiVersion,
}

/// Tùy chọn chuyển đổi địa chỉ V1↔V2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversionOptions {
    pub from: ApiVersion,
    pub to: ApiVersion,
}

/// Cấu hình tạo VietGeo.
#[derive(Debug, Clone)]
pub struct VietGeoConfig {
    pub version: ApiVersion,
    pub base_url: String,
    pub timeout_secs: u64,
    pub local: Locale,
    pub cache: bool,
    pub cache_ttl_seconds: u64,
    pub extra_headers: reqwest::header::HeaderMap,
}

impl Default for VietGeoConfig {
    fn default() -> Self {
        Self {
            version: ApiVersion::V1,
            base_url: DEFAULT_BASE_URL.to_string(),
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            local: Locale::Vn,
            cache: true,
            cache_ttl_seconds: 0,
            extra_headers: reqwest::header::HeaderMap::new(),
        }
    }
}
