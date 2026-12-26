//! HTTP client for VietGeo Public API.
//!
//! Thin reqwest-based client with timeout, unified error handling, and typed
//! responses. No business logic lives here; it only talks to the API.

use crate::errors::{VietGeoError, VietGeoResult};
use crate::types::{
    AddressPathV1, AddressPathV2, ConversionAddress, DistrictPathV1, DistrictUnit, Locale,
    NewAddressRequest, OldAddressRequest, ProvinceUnit, ProvinceV1, ProvinceV2, WardUnit,
};
use serde::de::DeserializeOwned;
use std::time::Duration;

const DEFAULT_BASE_URL: &str = "https://vietgeo.nhathaodev.com";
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
///     let provinces = v1.get_province(None).await?;
///     let converted = v1.convert_v1_to_v2(
///         &vietgeo::types::OldAddressRequest {
///             province_code: "01".to_string(),
///             district_code: Some("001".to_string()),
///             ward_code: Some("00016".to_string()),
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

    /// GET /api/v1 — Toàn bộ cây v1 (tỉnh → huyện → xã).
    pub async fn tree(&self, local: Option<Locale>) -> VietGeoResult<Vec<ProvinceV1>> {
        self.base.get("/api/v1", local).await
    }

    /// GET /api/v1/p — Danh sách tỉnh, thành phố, không kèm đơn vị con.
    pub async fn get_province(&self, local: Option<Locale>) -> VietGeoResult<Vec<ProvinceUnit>> {
        self.base.get("/api/v1/p", local).await
    }

    /// GET /api/v1/d/{code} — Huyện thuộc tỉnh có mã hoặc slug đã cho.
    pub async fn get_district(
        &self,
        province: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<DistrictUnit>> {
        let path = format!("/api/v1/d/{}", urlencoding::encode(province));
        self.base.get(&path, local).await
    }

    /// GET /api/v1/w/{code} — Xã thuộc huyện có mã hoặc slug đã cho.
    pub async fn get_ward(
        &self,
        district: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<WardUnit>> {
        let path = format!("/api/v1/w/{}", urlencoding::encode(district));
        self.base.get(&path, local).await
    }

    /// GET /api/v1/d/{code}/path — Chuỗi tổ tiên cấp huyện.
    pub async fn get_district_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<DistrictPathV1> {
        let path = format!("/api/v1/d/{}/path", urlencoding::encode(code));
        self.base.get(&path, local).await
    }

    /// GET /api/v1/w/{code}/path — Chuỗi tổ tiên cấp xã.
    pub async fn get_ward_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<AddressPathV1> {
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
///     let provinces = v2.get_province(None).await?;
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

    /// GET /api/v2 — Toàn bộ cây v2 (tỉnh → xã).
    pub async fn tree(&self, local: Option<Locale>) -> VietGeoResult<Vec<ProvinceV2>> {
        self.base.get("/api/v2", local).await
    }

    /// GET /api/v2/p — Danh sách tỉnh, thành phố, không kèm đơn vị con.
    pub async fn get_province(&self, local: Option<Locale>) -> VietGeoResult<Vec<ProvinceUnit>> {
        self.base.get("/api/v2/p", local).await
    }

    /// GET /api/v2/w/{code} — Xã thuộc tỉnh có mã hoặc slug đã cho.
    pub async fn get_ward(
        &self,
        province: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<WardUnit>> {
        let path = format!("/api/v2/w/{}", urlencoding::encode(province));
        self.base.get(&path, local).await
    }

    /// GET /api/v2/w/{code}/path — Chuỗi tổ tiên cấp xã.
    pub async fn get_ward_path(
        &self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<AddressPathV2> {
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

    #[tokio::test]
    async fn client_starts_tls_handshake_for_https() {
        use tokio::{io::AsyncReadExt, net::TcpListener, time::timeout};

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("https://{}", listener.local_addr().unwrap());
        let client = VietGeoV1::new().unwrap();
        let server = async {
            let (mut socket, _) = timeout(Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut first_byte = [0];
            socket.read_exact(&mut first_byte).await.unwrap();
            assert_eq!(first_byte[0], 0x16);
        };
        let (_, response) = tokio::join!(server, client.base.client.get(url).send());
        assert!(response.is_err());
    }

    #[tokio::test]
    async fn tree_and_province_list_use_distinct_routes() {
        use tokio::{
            io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
            net::TcpListener,
        };

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let mut v1 = VietGeoV1::new().unwrap();
        let mut v2 = VietGeoV2::new().unwrap();
        v1.base.base_url.clone_from(&base_url);
        v2.base.base_url = base_url;

        let server = tokio::spawn(async move {
            for expected in [
                "/api/v1",
                "/api/v1/p?local=en",
                "/api/v1/d/01?local=en",
                "/api/v1/w/001",
                "/api/v2",
                "/api/v2/p?local=en",
                "/api/v2/w/01?local=en",
                "/api/v1/d/001/path",
                "/api/v1/w/00008/path",
                "/api/v2/w/00008/path?local=en",
            ] {
                let (socket, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
                    .await
                    .unwrap()
                    .unwrap();
                let mut reader = BufReader::new(socket);
                let mut line = String::new();
                reader.read_line(&mut line).await.unwrap();
                assert_eq!(line, format!("GET {expected} HTTP/1.1\r\n"));
                loop {
                    line.clear();
                    if reader.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let unit = |code| {
                    serde_json::json!({
                        "code": code, "name": "Test", "full_name": "Test", "type": "Test", "slug": "test"
                    })
                };
                let body = if expected == "/api/v1/d/001/path" {
                    serde_json::json!({"province": unit("01"), "district": unit("001")}).to_string()
                } else if expected == "/api/v1/w/00008/path" {
                    serde_json::json!({"province": unit("01"), "district": unit("001"), "ward": unit("00008")}).to_string()
                } else if expected == "/api/v2/w/00008/path?local=en" {
                    serde_json::json!({"province": unit("01"), "ward": unit("00008")}).to_string()
                } else {
                    "[]".to_owned()
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                reader
                    .get_mut()
                    .write_all(response.as_bytes())
                    .await
                    .unwrap();
            }
        });

        let (requests, server) = tokio::join!(
            async {
                v1.tree(None).await?;
                v1.get_province(Some(Locale::En)).await?;
                v1.get_district("01", Some(Locale::En)).await?;
                v1.get_ward("001", None).await?;
                v2.tree(None).await?;
                v2.get_province(Some(Locale::En)).await?;
                v2.get_ward("01", Some(Locale::En)).await?;
                assert_eq!(
                    v1.get_district_path("001", None).await?.district.code,
                    "001"
                );
                assert_eq!(v1.get_ward_path("00008", None).await?.ward.code, "00008");
                assert_eq!(
                    v2.get_ward_path("00008", Some(Locale::En)).await?.ward.code,
                    "00008"
                );
                Ok::<_, VietGeoError>(())
            },
            server,
        );
        server.unwrap();
        requests.unwrap();
    }
}
