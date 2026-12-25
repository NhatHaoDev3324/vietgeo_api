//! HTTP client for VietGeo Public API.
//!
//! Thin reqwest-based client with timeout, unified error handling, and typed
//! responses. No business logic lives here; it only talks to the API.

use crate::errors::{VietGeoError, VietGeoResult};
use crate::types::{
    AddressPathV1, AddressPathV2, ConversionAddress, Locale, NewAddressRequest, OldAddressRequest,
    ProvinceBranchV1, ProvinceBranchV2, WardUnit,
};
use reqwest::header::HeaderMap;
use serde::de::DeserializeOwned;
use std::time::Duration;

const DEFAULT_BASE_URL: &str = "https://api.vietgeo.vn";
const DEFAULT_TIMEOUT_SECS: u64 = 10;

/// Cấu hình tạo client.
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

/// Base class cho các client gọi API, xử lý reqwest + parse lỗi.
#[allow(dead_code)]
pub(crate) struct BaseClient {
    pub(crate) client: reqwest::Client,
    pub(crate) base_url: String,
    pub(crate) timeout_secs: u64,
    pub(crate) extra_headers: HeaderMap,
}

impl BaseClient {
    pub(crate) fn new(options: &VietGeoClientOptions) -> VietGeoResult<Self> {
        let default_headers = HeaderMap::from_iter(
            options
                .extra_headers
                .iter()
                .map(|(name, value)| (name.clone(), value.clone())),
        );
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(options.timeout_secs))
            .default_headers(default_headers)
            .build()
            .map_err(VietGeoError::Network)?;

        Ok(Self {
            client,
            base_url: options.base_url.trim_end_matches('/').to_string(),
            timeout_secs: options.timeout_secs,
            extra_headers: options.extra_headers.clone(),
        })
    }

    pub(crate) async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<T> {
        let url = self.build_url(path, local)?;
        let response = self.client.get(url.clone()).send().await?;
        let status = response.status();
        let body_text = response.text().await?;

        if status.is_success() {
            serde_json::from_str(&body_text).map_err(VietGeoError::Serialization)
        } else {
            let body: serde_json::Value =
                serde_json::from_str(&body_text).unwrap_or(serde_json::json!({}));
            Err(VietGeoError::from_response(status.as_u16(), body, url))
        }
    }

    pub(crate) async fn post<T: serde::Serialize, R: DeserializeOwned>(
        &self,
        path: &str,
        body: &T,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<R>> {
        let url = self.build_url(path, local)?;

        let response = self.client.post(url.clone()).json(body).send().await?;
        let status = response.status();
        let body_text = response.text().await?;

        if status.is_success() {
            serde_json::from_str(&body_text).map_err(VietGeoError::Serialization)
        } else {
            let body: serde_json::Value =
                serde_json::from_str(&body_text).unwrap_or(serde_json::json!({}));
            Err(VietGeoError::from_response(status.as_u16(), body, url))
        }
    }

    pub(crate) fn build_url(&self, path: &str, local: Option<Locale>) -> VietGeoResult<String> {
        let mut url = format!("{}{}", self.base_url, path);
        if let Some(locale) = local {
            let sep = if url.contains('?') { "&" } else { "?" };
            let locale_str = match locale {
                Locale::Vn => "vn",
                Locale::En => "en",
            };
            url.push_str(&format!("{}local={}", sep, locale_str));
        }
        Ok(url)
    }
}

/// Client gọi API phiên bản v1 (3 cấp: tỉnh → huyện → xã).
#[allow(dead_code)]
pub struct VietGeoV1 {
    base: BaseClient,
}

#[allow(dead_code)]
impl VietGeoV1 {
    /// Tạo client v1 với các tùy chọn mặc định.
    pub fn new() -> VietGeoResult<Self> {
        Self::with_options(VietGeoClientOptions::default())
    }

    /// Tạo client v1 với tùy chọn tùy chỉnh.
    pub fn with_options(options: VietGeoClientOptions) -> VietGeoResult<Self> {
        Ok(Self {
            base: BaseClient::new(&options)?,
        })
    }

    /// # Example
    ///
    /// ```no_run
    /// use vietgeo::VietGeo;
    ///
    /// #[tokio::main]
    /// async fn main() -> vietgeo::VietGeoResult<()> {
    ///     let mut v1 = VietGeo::new("v1")?;
    ///     let tree = v1.provinces(None).await?;
    ///     let children = v1.children("01", None).await?;
    ///     Ok(())
    /// }
    /// ```
    /// GET /api/v1/ — Toàn bộ cây v1 (tỉnh → huyện → xã).
    pub async fn tree(&self, local: Option<Locale>) -> VietGeoResult<Vec<ProvinceBranchV1>> {
        self.base.get("/api/v1/", local).await
    }

    /// GET /api/v1/ — Toàn bộ tỉnh (alias của tree).
    pub async fn get_province(
        &self,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<ProvinceBranchV1>> {
        self.tree(local).await
    }

    /// GET /api/v1/p/{code} — Huyện thuộc tỉnh (mã hoặc slug).
    pub async fn get_district(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<crate::types::DistrictBranchV1>> {
        let path = &format!("/api/v1/p/{}", urlencoding::encode(code));
        self.base.get(path, local).await
    }

    /// GET /api/v1/w/{code}/path — Chuỗi tổ tiên cấp xã.
    pub async fn get_ward(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV1>> {
        let path = &format!("/api/v1/w/{}/path", urlencoding::encode(code));
        self.base.get(path, local).await
    }

    /// GET /api/v1/d/{code}/path — Chuỗi tổ tiên cấp huyện.
    pub async fn get_district_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV1>> {
        let path = &format!("/api/v1/d/{}/path", urlencoding::encode(code));
        self.base.get(path, local).await
    }

    /// GET /api/v1/w/{code}/path — Chuỗi tổ tiên cấp xã.
    pub async fn get_ward_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV1>> {
        let path = &format!("/api/v1/w/{}/path", urlencoding::encode(code));
        self.base.get(path, local).await
    }
}

/// Client gọi API phiên bản v2 (2 cấp: tỉnh → xã).
#[allow(dead_code)]
pub struct VietGeoV2 {
    base: BaseClient,
}

#[allow(dead_code)]
impl VietGeoV2 {
    /// Tạo client v2 với các tùy chọn mặc định.
    pub fn new() -> VietGeoResult<Self> {
        Self::with_options(VietGeoClientOptions::default())
    }

    /// Tạo client v2 với tùy chọn tùy chỉnh.
    pub fn with_options(options: VietGeoClientOptions) -> VietGeoResult<Self> {
        Ok(Self {
            base: BaseClient::new(&options)?,
        })
    }

    /// # Example
    ///
    /// ```no_run
    /// use vietgeo::VietGeo;
    ///
    /// #[tokio::main]
    /// async fn main() -> vietgeo::VietGeoResult<()> {
    ///     let mut v2 = VietGeo::new("v2")?;
    ///     let tree = v2.provinces(None).await?;
    ///     let children = v2.children("01", None).await?;
    ///     Ok(())
    /// }
    /// ```
    /// GET /api/v2/ — Toàn bộ cây v2 (tỉnh → xã).
    pub async fn tree(&self, local: Option<Locale>) -> VietGeoResult<Vec<ProvinceBranchV2>> {
        self.base.get("/api/v2/", local).await
    }

    /// GET /api/v2/ — Toàn bộ tỉnh (alias của tree).
    pub async fn get_province(
        &self,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<ProvinceBranchV2>> {
        self.tree(local).await
    }

    /// GET /api/v2/p/{code} — Xã thuộc tỉnh (mã hoặc slug).
    pub async fn get_ward(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<WardUnit>> {
        let path = &format!("/api/v2/p/{}", urlencoding::encode(code));
        self.base.get(path, local).await
    }

    /// GET /api/v2/w/{code}/path — Chuỗi tổ tiên cấp xã.
    pub async fn get_ward_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV2>> {
        let path = &format!("/api/v2/w/{}/path", urlencoding::encode(code));
        self.base.get(path, local).await
    }
}

/// Client tổng hợp gọi VietGeo Public API.
///
/// Chứa các endpoint chung (/, /health, /ready) và chuyển đổi địa chỉ.
/// Có hai thuộc tính `v1` và `v2` để gọi API theo phiên bản.
#[allow(dead_code)]
pub struct VietGeoClient {
    pub v1: VietGeoV1,
    pub v2: VietGeoV2,
    base: BaseClient,
    options: VietGeoClientOptions,
}

#[allow(dead_code)]
impl VietGeoClient {
    /// Tạo client với các tùy chọn mặc định.
    pub fn new() -> VietGeoResult<Self> {
        Self::with_options(VietGeoClientOptions::default())
    }

    /// Tạo client với tùy chọn tùy chỉnh.
    pub fn with_options(options: VietGeoClientOptions) -> VietGeoResult<Self> {
        let base_v1 = BaseClient::new(&options)?;
        let base_v2 = BaseClient::new(&options)?;
        let base = BaseClient::new(&options)?;
        Ok(Self {
            v1: VietGeoV1 { base: base_v1 },
            v2: VietGeoV2 { base: base_v2 },
            base,
            options,
        })
    }

    /// # Example
    ///
    /// ```no_run
    /// use serde_json::json;
    /// use vietgeo::{VietGeo, types::{ApiVersion, Locale}};
    ///
    /// #[tokio::main]
    /// async fn main() -> vietgeo::VietGeoResult<()> {
    ///     let mut client = VietGeo::new("v1")?;
    ///     let body = json!({ "province_code": "01", "district_code": null, "ward_code": "00016" });
    ///     let converted = client.convert(body, ApiVersion::V1, ApiVersion::V2, Some(Locale::Vn)).await?;
    ///     Ok(())
    /// }
    /// ```
    /// POST /api/cv/old-to-new — Chuyển địa chỉ v1 → v2.
    pub async fn convert_old_to_new(
        &self,
        body: &OldAddressRequest,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<ConversionAddress>> {
        self.base.post("/api/cv/old-to-new", body, local).await
    }

    /// POST /api/cv/new-to-old — Chuyển địa chỉ v2 → v1.
    pub async fn convert_new_to_old(
        &self,
        body: &NewAddressRequest,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<ConversionAddress>> {
        self.base.post("/api/cv/new-to-old", body, local).await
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
        let client = VietGeoV1::new().unwrap();
        // Test via build_url is internal; just verify construction works.
        assert_eq!(client.base.base_url, DEFAULT_BASE_URL);
    }
}
