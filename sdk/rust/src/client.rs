//! HTTP client for VietGeo Public API.
//!
//! Thin reqwest-based client with timeout, unified error handling, and typed
//! responses. No business logic lives here; it only talks to the API.

use crate::errors::{VietGeoError, VietGeoResult};
use crate::types::{
    AddressPathV1, AddressPathV2, ConversionAddress, HealthResponse, HomeResponse, Locale,
    NewAddressRequest, OldAddressRequest, ProvinceBranchV1, ProvinceBranchV2, ReadyResponse,
};
use reqwest::header::HeaderMap;
use serde::de::DeserializeOwned;
use std::time::Duration;

const DEFAULT_BASE_URL: &str = "https://api.vietgeo.vn";
const DEFAULT_TIMEOUT_SECS: u64 = 10;

/** Cấu hình tạo client. */
#[derive(Debug, Clone)]
pub struct VietGeoClientOptions {
    /// Base URL của API. Mặc định là production server.
    pub base_url: String,
    /// Thời gian chờ request tính bằng giây. Mặc định 10.
    pub timeout_secs: u64,
    /// Header Authorization tùy chọn (hiện API không yêu cầu auth).
    pub extra_headers: HeaderMap,
}

impl Default for VietGeoClientOptions {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_string(),
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            extra_headers: HeaderMap::new(),
        }
    }
}

/**
 * Client gọi VietGeo Public API.
 *
 * Sử dụng reqwest, không phụ thuộc HTTP client nặng. Tất cả lỗi HTTP
 * được chuyển thành VietGeoError.
 */
pub struct VietGeoClient {
    client: reqwest::Client,
    base_url: String,
}

impl VietGeoClient {
    /// Tạo client với các tùy chọn mặc định.
    pub fn new() -> VietGeoResult<Self> {
        Self::with_options(VietGeoClientOptions::default())
    }

    /// Tạo client với tùy chọn tùy chỉnh.
    pub fn with_options(options: VietGeoClientOptions) -> VietGeoResult<Self> {
        let default_headers = HeaderMap::from_iter(
            options.extra_headers.iter().map(|(name, value)| (name.clone(), value.clone())),
        );

        let builder = reqwest::Client::builder()
            .timeout(Duration::from_secs(options.timeout_secs))
            .default_headers(default_headers);

        let client = builder.build().map_err(VietGeoError::Network)?;

        Ok(Self {
            client,
            base_url: options.base_url.trim_end_matches('/').to_string(),
        })
    }

    /// Trả về base URL đang sử dụng.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> VietGeoResult<T> {
        let url = format!("{}{}", self.base_url, path);
        let response = self.client.get(url.clone()).send().await?;

        let status = response.status();
        let body_text = response.text().await?;

        if status.is_success() {
            serde_json::from_str(&body_text).map_err(VietGeoError::Serialization)
        } else {
            let body: serde_json::Value = serde_json::from_str(&body_text)
                .unwrap_or(serde_json::json!({}));
            Err(VietGeoError::from_response(status.as_u16(), body, url))
        }
    }

    async fn post<T: DeserializeOwned, B: serde::Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> VietGeoResult<T> {
        let url = format!("{}{}", self.base_url, path);
        let response = self.client.post(url.clone()).json(body).send().await?;

        let status = response.status();
        let body_text = response.text().await?;

        if status.is_success() {
            serde_json::from_str(&body_text).map_err(VietGeoError::Serialization)
        } else {
            let body: serde_json::Value = serde_json::from_str(&body_text)
                .unwrap_or(serde_json::json!({}));
            Err(VietGeoError::from_response(status.as_u16(), body, url))
        }
    }

    /// Xây dựng query string từ tham số tùy chọn.
    fn query_string(params: &[(&str, Option<&str>)]) -> String {
        let pairs: Vec<String> = params
            .iter()
            .filter_map(|(key, value)| value.map(|v| format!("{}={}", key, v)))
            .collect();
        if pairs.is_empty() {
            String::new()
        } else {
            format!("?{}", pairs.join("&"))
        }
    }

    /* ── Service ── */

    /// GET / — Trang chủ, tương thích.
    pub async fn get_home(&self) -> VietGeoResult<HomeResponse> {
        self.get("/").await
    }

    /// GET /health — Liveness, không truy vấn DB.
    pub async fn get_health(&self) -> VietGeoResult<HealthResponse> {
        self.get("/health").await
    }

    /// GET /ready — Readiness, kiểm tra DB và dữ liệu.
    pub async fn get_ready(&self) -> VietGeoResult<ReadyResponse> {
        self.get("/ready").await
    }

    /* ── Administrative units v1 ── */

    /// GET /api/v1/ — Toàn bộ cây v1 (tỉnh → huyện → xã).
    pub async fn get_tree_v1(&self, local: Option<Locale>) -> VietGeoResult<Vec<ProvinceBranchV1>> {
        let path = format!("/api/v1/{}", Self::query_string(&[("local", local.map(|l| match l {
            Locale::Vn => "vn",
            Locale::En => "en",
        }))]));
        self.get(&path).await
    }

    /// GET /api/v1/p/{code} — Các huyện thuộc tỉnh.
    pub async fn get_province_children_v1(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<crate::types::DistrictUnit>> {
        let path = format!(
            "/api/v1/p/{}{}",
            urlencoding::encode(code),
            Self::query_string(&[("local", local.map(|l| match l {
                Locale::Vn => "vn",
                Locale::En => "en",
            }))])
        );
        self.get(&path).await
    }

    /// GET /api/v1/d/{code} — Các xã thuộc huyện.
    pub async fn get_district_children_v1(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<crate::types::WardUnit>> {
        let path = format!(
            "/api/v1/d/{}{}",
            urlencoding::encode(code),
            Self::query_string(&[("local", local.map(|l| match l {
                Locale::Vn => "vn",
                Locale::En => "en",
            }))])
        );
        self.get(&path).await
    }

    /// GET /api/v1/d/{code}/path — Chuỗi cha cấp huyện.
    pub async fn get_district_path_v1(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV1>> {
        let path = format!(
            "/api/v1/d/{}/path{}",
            urlencoding::encode(code),
            Self::query_string(&[("local", local.map(|l| match l {
                Locale::Vn => "vn",
                Locale::En => "en",
            }))])
        );
        self.get(&path).await
    }

    /// GET /api/v1/w/{code}/path — Chuỗi cha cấp xã v1.
    pub async fn get_ward_path_v1(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV1>> {
        let path = format!(
            "/api/v1/w/{}/path{}",
            urlencoding::encode(code),
            Self::query_string(&[("local", local.map(|l| match l {
                Locale::Vn => "vn",
                Locale::En => "en",
            }))])
        );
        self.get(&path).await
    }

    /* ── Administrative units v2 ── */

    /// GET /api/v2/ — Toàn bộ cây v2 (tỉnh → xã).
    pub async fn get_tree_v2(&self, local: Option<Locale>) -> VietGeoResult<Vec<ProvinceBranchV2>> {
        let path = format!("/api/v2/{}", Self::query_string(&[("local", local.map(|l| match l {
            Locale::Vn => "vn",
            Locale::En => "en",
        }))]));
        self.get(&path).await
    }

    /// GET /api/v2/p/{code} — Các xã thuộc tỉnh.
    pub async fn get_province_children_v2(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<crate::types::WardUnit>> {
        let path = format!(
            "/api/v2/p/{}{}",
            urlencoding::encode(code),
            Self::query_string(&[("local", local.map(|l| match l {
                Locale::Vn => "vn",
                Locale::En => "en",
            }))])
        );
        self.get(&path).await
    }

    /// GET /api/v2/w/{code}/path — Chuỗi cha cấp xã v2.
    pub async fn get_ward_path_v2(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV2>> {
        let path = format!(
            "/api/v2/w/{}/path{}",
            urlencoding::encode(code),
            Self::query_string(&[("local", local.map(|l| match l {
                Locale::Vn => "vn",
                Locale::En => "en",
            }))])
        );
        self.get(&path).await
    }

    /* ── Address conversion ── */

    /// POST /api/cv/old-to-new — Chuyển địa chỉ v1 sang v2.
    pub async fn convert_old_to_new(
        &self,
        body: &OldAddressRequest,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<ConversionAddress>> {
        let path = format!(
            "/api/cv/old-to-new{}",
            Self::query_string(&[("local", local.map(|l| match l {
                Locale::Vn => "vn",
                Locale::En => "en",
            }))])
        );
        self.post(&path, body).await
    }

    /// POST /api/cv/new-to-old — Chuyển địa chỉ v2 sang v1.
    pub async fn convert_new_to_old(
        &self,
        body: &NewAddressRequest,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<ConversionAddress>> {
        let path = format!(
            "/api/cv/new-to-old{}",
            Self::query_string(&[("local", local.map(|l| match l {
                Locale::Vn => "vn",
                Locale::En => "en",
            }))])
        );
        self.post(&path, body).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_options_have_expected_values() {
        let options = VietGeoClientOptions::default();
        assert_eq!(options.base_url, DEFAULT_BASE_URL);
        assert_eq!(options.timeout_secs, DEFAULT_TIMEOUT_SECS);
    }

    #[test]
    fn query_string_empty_when_no_params() {
        let result = VietGeoClient::query_string(&[]);
        assert!(result.is_empty());
    }

    #[test]
    fn query_string_with_params() {
        let result = VietGeoClient::query_string(&[("local", Some("vn"))]);
        assert_eq!(result, "?local=vn");
    }

    #[test]
    fn query_string_skips_none_params() {
        let result = VietGeoClient::query_string(&[("local", None::<&str>)]);
        assert!(result.is_empty());
    }
}
