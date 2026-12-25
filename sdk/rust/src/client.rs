//! HTTP client for VietGeo Public API.
//!
//! Thin reqwest-based client with timeout, unified error handling, and typed
//! responses. No business logic lives here; it only talks to the API.

use crate::errors::{VietGeoError, VietGeoResult};
use crate::types::{
    AddressPathV1, AddressPathV2, ConversionAddress, DistrictBranchV1, DistrictPathV1, Locale,
    NewAddressRequest, OldAddressRequest, ProvinceBranchV1, ProvinceBranchV2, WardUnit,
};
use serde::de::DeserializeOwned;
use std::time::Duration;

const DEFAULT_BASE_URL: &str = "https://api.vietgeo.vn";
const DEFAULT_TIMEOUT_SECS: u64 = 10;

/// Base class cho các client gọi API, xử lý reqwest + parse lỗi.
pub(crate) struct BaseClient {
    pub(crate) client: reqwest::Client,
    pub(crate) base_url: String,
}

impl BaseClient {
    pub(crate) fn new() -> VietGeoResult<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(DEFAULT_TIMEOUT_SECS))
            .build()
            .map_err(VietGeoError::Network)?;

        Ok(Self {
            client,
            base_url: DEFAULT_BASE_URL.to_string(),
        })
    }

    pub(crate) async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<T> {
        let url = self.build_url(path, local);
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
        let url = self.build_url(path, local);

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

    fn build_url(&self, path: &str, local: Option<Locale>) -> String {
        let mut url = format!("{}{}", self.base_url, path);
        if let Some(locale) = local {
            let sep = if url.contains('?') { "&" } else { "?" };
            let locale_str = match locale {
                Locale::Vn => "vn",
                Locale::En => "en",
            };
            url.push_str(&format!("{}local={}", sep, locale_str));
        }
        url
    }
}

/// Client gọi API phiên bản v1 (3 cấp: tỉnh → huyện → xã).
///
/// # Example
///
/// ```no_run
/// use vietgeo::VietGeoV1;
///
/// #[tokio::main]
/// async fn main() -> vietgeo::VietGeoResult<()> {
///     let v1 = VietGeoV1::new()?;
///     let tree = v1.tree(None).await?;
///     let districts = v1.get_district("01", None).await?;
///     let converted = v1.convert_v1_to_v2(
///         &vietgeo::types::OldAddressRequest {
///             province_code: "01".to_string(),
///             district_code: "001".to_string(),
///             ward_code: "00016".to_string(),
///         },
///         None,
///     ).await?;
///     Ok(())
/// }
/// ```
pub struct VietGeoV1 {
    base: BaseClient,
}

impl VietGeoV1 {
    /// Tạo client v1.
    pub fn new() -> VietGeoResult<Self> {
        Ok(Self {
            base: BaseClient::new()?,
        })
    }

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
    ) -> VietGeoResult<Vec<DistrictBranchV1>> {
        let path = format!("/api/v1/p/{}", urlencoding::encode(code));
        self.base.get(&path, local).await
    }

    /// GET /api/v1/w/{code}/path — Chuỗi tổ tiên cấp xã.
    pub async fn get_ward(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV1>> {
        let path = format!("/api/v1/w/{}/path", urlencoding::encode(code));
        self.base.get(&path, local).await
    }

    /// GET /api/v1/d/{code}/path — Chuỗi tổ tiên cấp huyện.
    pub async fn get_district_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<DistrictPathV1>> {
        let path = format!("/api/v1/d/{}/path", urlencoding::encode(code));
        self.base.get(&path, local).await
    }

    /// GET /api/v1/w/{code}/path — Chuỗi tổ tiên cấp xã.
    pub async fn get_ward_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV1>> {
        let path = format!("/api/v1/w/{}/path", urlencoding::encode(code));
        self.base.get(&path, local).await
    }

    /// POST /api/cv/old-to-new — Chuyển địa chỉ v1 → v2.
    pub async fn convert_v1_to_v2(
        &self,
        body: &OldAddressRequest,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<ConversionAddress>> {
        self.base.post("/api/cv/old-to-new", body, local).await
    }
}

/// Client gọi API phiên bản v2 (2 cấp: tỉnh → xã).
///
/// # Example
///
/// ```no_run
/// use vietgeo::VietGeoV2;
///
/// #[tokio::main]
/// async fn main() -> vietgeo::VietGeoResult<()> {
///     let v2 = VietGeoV2::new()?;
///     let tree = v2.tree(None).await?;
///     let wards = v2.get_ward("01", None).await?;
///     Ok(())
/// }
/// ```
pub struct VietGeoV2 {
    base: BaseClient,
}

impl VietGeoV2 {
    /// Tạo client v2.
    pub fn new() -> VietGeoResult<Self> {
        Ok(Self {
            base: BaseClient::new()?,
        })
    }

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
        let path = format!("/api/v2/p/{}", urlencoding::encode(code));
        self.base.get(&path, local).await
    }

    /// GET /api/v2/w/{code}/path — Chuỗi tổ tiên cấp xã.
    pub async fn get_ward_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<AddressPathV2>> {
        let path = format!("/api/v2/w/{}/path", urlencoding::encode(code));
        self.base.get(&path, local).await
    }

    /// POST /api/cv/new-to-old — Chuyển địa chỉ v2 → v1.
    pub async fn convert_v2_to_v1(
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
    fn default_base_url_is_production() {
        let client = VietGeoV1::new().unwrap();
        assert_eq!(client.base.base_url, DEFAULT_BASE_URL);
    }

    #[test]
    fn query_string_added_when_local_present() {
        let client = VietGeoV1::new().unwrap();
        assert_eq!(
            client.base.build_url("/api/v1/", Some(Locale::En)),
            "https://api.vietgeo.vn/api/v1/?local=en"
        );
        assert_eq!(
            client.base.build_url("/api/v1/", None),
            "https://api.vietgeo.vn/api/v1/"
        );
    }
}
