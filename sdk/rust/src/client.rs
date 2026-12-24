//! HTTP client for VietGeo Public API.
//!
//! Thin reqwest-based client with timeout, unified error handling, and typed
//! responses. No business logic lives here; it only talks to the API.

use crate::errors::{VietGeoError, VietGeoResult};
use crate::types::{
    AddressPathV1, AddressPathV2, ConversionAddress, HealthResponse, HomeResponse, Locale,
    NewAddressRequest, OldAddressRequest, ProvinceBranchV1, ProvinceBranchV2, ReadyResponse,
    WardUnit,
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
    /// Header tùy chọn (hiện API không yêu cầu auth).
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

/** Client chung cho các endpoint service (/, /health, /ready). */
#[allow(dead_code)]
struct ServiceClient {
    client: reqwest::Client,
    base_url: String,
}

impl ServiceClient {
    async fn home(&self) -> VietGeoResult<HomeResponse> {
        self.fetch_get("/").await
    }

    async fn health(&self) -> VietGeoResult<HealthResponse> {
        self.fetch_get("/health").await
    }

    async fn ready(&self) -> VietGeoResult<ReadyResponse> {
        self.fetch_get("/ready").await
    }

    async fn fetch_get<T: DeserializeOwned>(&self, path: &str) -> VietGeoResult<T> {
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
}

/** Client cho namespace v1 (GET /api/v1/...). */
pub struct VietGeoV1Client {
    client: reqwest::Client,
    base_url: String,
}

impl VietGeoV1Client {
    /// GET /api/v1/ — Toàn bộ cây v1 (tỉnh → huyện → xã).
    pub async fn tree(&self, local: Option<Locale>) -> VietGeoResult<Vec<ProvinceBranchV1>> {
        let url = self.build_url("/api/v1/", local)?;
        self.get_vec(url).await
    }

    /// GET /api/v1/p/{code} — Huyện thuộc tỉnh (mã hoặc slug).
    pub async fn children(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<crate::types::DistrictBranchV1>> {
        let url = self.build_url(&format!("/api/v1/p/{}", urlencoding::encode(code)), local)?;
        self.get_vec(url).await
    }

    /// GET /api/v1/d/{code}/path — Chuỗi tổ tiên cấp huyện.
    pub async fn district_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV1>> {
        let url = self.build_url(&format!("/api/v1/d/{}/path", urlencoding::encode(code)), local)?;
        self.get_vec(url).await
    }

    /// GET /api/v1/w/{code}/path — Chuỗi tổ tiên cấp xã.
    pub async fn ward_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV1>> {
        let url = self.build_url(&format!("/api/v1/w/{}/path", urlencoding::encode(code)), local)?;
        self.get_vec(url).await
    }

    fn build_url(&self, path: &str, local: Option<Locale>) -> VietGeoResult<String> {
        let mut url = format!("{}{}", self.base_url, path);
        if let Some(locale) = local {
            let sep = if url.contains('?') { "&" } else { "?" };
            url.push_str(&format!("{}local={}", sep, locale as u8));
        }
        Ok(url)
    }

    async fn get_vec<T: DeserializeOwned>(&self, url: String) -> VietGeoResult<Vec<T>> {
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
}

/** Client cho namespace v2 (GET /api/v2/...). */
pub struct VietGeoV2Client {
    client: reqwest::Client,
    base_url: String,
}

impl VietGeoV2Client {
    /// GET /api/v2/ — Toàn bộ cây v2 (tỉnh → xã).
    pub async fn tree(&self, local: Option<Locale>) -> VietGeoResult<Vec<ProvinceBranchV2>> {
        let url = self.build_url("/api/v2/", local)?;
        self.get_vec(url).await
    }

    /// GET /api/v2/p/{code} — Xã thuộc tỉnh (mã hoặc slug).
    pub async fn children(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<WardUnit>> {
        let url = self.build_url(&format!("/api/v2/p/{}", urlencoding::encode(code)), local)?;
        self.get_vec(url).await
    }

    /// GET /api/v2/w/{code}/path — Chuỗi tổ tiên cấp xã.
    pub async fn ward_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV2>> {
        let url = self.build_url(&format!("/api/v2/w/{}/path", urlencoding::encode(code)), local)?;
        self.get_vec(url).await
    }

    fn build_url(&self, path: &str, local: Option<Locale>) -> VietGeoResult<String> {
        let mut url = format!("{}{}", self.base_url, path);
        if let Some(locale) = local {
            let sep = if url.contains('?') { "&" } else { "?" };
            url.push_str(&format!("{}local={}", sep, locale as u8));
        }
        Ok(url)
    }

    async fn get_vec<T: DeserializeOwned>(&self, url: String) -> VietGeoResult<Vec<T>> {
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
}

/// Client gọi VietGeo Public API.
///
/// Sử dụng reqwest, không phụ thuộc HTTP client nặng. Tất cả lỗi HTTP
/// được chuyển thành VietGeoError.
///
/// Có hai namespace:
/// - `client.v1` — API phiên bản v1 (3 cấp: tỉnh → huyện → xã)
/// - `client.v2` — API phiên bản v2 (2 cấp: tỉnh → xã)
///
/// # Example
///
/// ```no_run
/// use vietgeo::{VietGeoClient, types::Locale};
///
/// #[tokio::main]
/// async fn main() -> vietgeo::VietGeoResult<()> {
///     let client = VietGeoClient::new()?;
///     let v1 = client.v1.tree(Some(Locale::Vn)).await?;
///     let v2 = client.v2.tree(Some(Locale::Vn)).await?;
///     Ok(())
/// }
/// ```
#[allow(dead_code)]
pub struct VietGeoClient {
    pub v1: VietGeoV1Client,
    pub v2: VietGeoV2Client,
    service: ServiceClient,
    base_url: String,
    timeout_secs: u64,
    extra_headers: HeaderMap,
}

impl VietGeoClient {
    /// Tạo client với các tùy chọn mặc định.
    pub fn new() -> VietGeoResult<Self> {
        Self::with_options(VietGeoClientOptions::default())
    }

    /// Tạo client với tùy chọn tùy chỉnh.
    pub fn with_options(options: VietGeoClientOptions) -> VietGeoResult<Self> {
        let base_url = options.base_url.trim_end_matches('/').to_string();
        let default_headers = HeaderMap::from_iter(
            options.extra_headers.iter().map(|(name, value)| (name.clone(), value.clone())),
        );

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(options.timeout_secs))
            .default_headers(default_headers)
            .build()
            .map_err(VietGeoError::Network)?;

        Ok(Self {
            base_url: base_url.clone(),
            timeout_secs: options.timeout_secs,
            extra_headers: options.extra_headers,
            v1: VietGeoV1Client {
                client: client.clone(),
                base_url: base_url.clone(),
            },
            v2: VietGeoV2Client {
                client: client.clone(),
                base_url: base_url.clone(),
            },
            service: ServiceClient {
                client,
                base_url: base_url.clone(),
            },
        })
    }

    /// GET / — Trang chủ.
    pub async fn home(&self) -> VietGeoResult<HomeResponse> {
        self.service.home().await
    }

    /// GET /health — Liveness check.
    pub async fn health(&self) -> VietGeoResult<HealthResponse> {
        self.service.health().await
    }

    /// GET /ready — Readiness check.
    pub async fn ready(&self) -> VietGeoResult<ReadyResponse> {
        self.service.ready().await
    }

    /// POST /api/cv/old-to-new — Chuyển địa chỉ v1 → v2.
    pub async fn convert_old_to_new(
        &self,
        body: &OldAddressRequest,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<ConversionAddress>> {
        self.post("/api/cv/old-to-new", body, local).await
    }

    /// POST /api/cv/new-to-old — Chuyển địa chỉ v2 → v1.
    pub async fn convert_new_to_old(
        &self,
        body: &NewAddressRequest,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<ConversionAddress>> {
        self.post("/api/cv/new-to-old", body, local).await
    }

    async fn post<T: serde::Serialize, R: DeserializeOwned>(
        &self,
        path: &str,
        body: &T,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<R>> {
        let mut url = format!("{}{}", self.base_url, path);
        if let Some(locale) = local {
            let sep = if url.contains('?') { "&" } else { "?" };
            let locale_str = match locale {
                Locale::Vn => "vn",
                Locale::En => "en",
            };
            url.push_str(&format!("{}local={}", sep, locale_str));
        }

        let response = self
            .service
            .client
            .post(url.clone())
            .json(body)
            .send()
            .await?;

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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_options_have_expected_values() {
        let opts = VietGeoClientOptions::default();
        assert_eq!(opts.base_url, DEFAULT_BASE_URL);
        assert_eq!(opts.timeout_secs, DEFAULT_TIMEOUT_SECS);
    }

    #[test]
    fn query_string_empty_when_no_params() {
        let client = VietGeoV1Client {
            client: reqwest::Client::new(),
            base_url: "https://api.example.com".to_string(),
        };
        let url = client.build_url("/api/v1/", None).unwrap();
        assert_eq!(url, "https://api.example.com/api/v1/");
    }

    #[test]
    fn query_string_skips_none_params() {
        let client = VietGeoV2Client {
            client: reqwest::Client::new(),
            base_url: "https://api.example.com".to_string(),
        };
        let url = client.build_url("/api/v2/", None).unwrap();
        assert_eq!(url, "https://api.example.com/api/v2/");
    }

    #[test]
    fn query_string_with_params() {
        let client = VietGeoV1Client {
            client: reqwest::Client::new(),
            base_url: "https://api.example.com".to_string(),
        };
        let url = client.build_url("/api/v1/", Some(crate::types::Locale::Vn)).unwrap();
        assert!(url.contains("local=0"));
    }
}
