//! Main VietGeo client for Rust.
//!
//! Single entry point for both V1 and V2 API versions.
//!
//! # Example
//!
//! ```no_run
//! use vietgeo::VietGeo;
//!
//! #[tokio::main]
//! async fn main() -> vietgeo::VietGeoResult<()> {
//!     let mut geo = VietGeo::new("v1")?;
//!     match geo.provinces(None).await? {
//!         vietgeo::types::ProvinceTree::V1(provinces) => {
//!             for province in provinces {
//!                 println!("{} ({})", province.name, province.code);
//!             }
//!         }
//!         vietgeo::types::ProvinceTree::V2(provinces) => {
//!             for province in provinces {
//!                 println!("{} ({})", province.name, province.code);
//!             }
//!         }
//!     }
//!     Ok(())
//! }
//! ```

use crate::VietGeoResult;
use crate::cache::GeoCache;
use crate::client::BaseClient;
use crate::client::VietGeoClientOptions;
use crate::convert::{build_new_to_old, build_old_to_new, resolve_conversion_options};
use crate::errors::VietGeoError;
use crate::search::{get_unit_by_code, get_unit_by_code_v2, search_units};
use crate::types::{
    ApiVersion, ChildrenResult, ConversionAddress, ConversionOptions, DistrictBranchV1, Locale,
    NewAddressRequest, OldAddressRequest, ProvinceBranchV1, ProvinceBranchV2, ProvinceTree,
    UnitMatch, VietGeoConfig, WardUnit,
};
use serde_json::Value;

/// Cấu hình phiên bản đang sử dụng (chứa endpoint pattern).
#[allow(dead_code)]
struct VersionConfig {
    version: ApiVersion,
    endpoints: VersionEndpoints,
}

#[allow(dead_code)]
struct VersionEndpoints {
    provinces: String,
    districts: Option<String>,
    wards: Option<String>,
    ward_path: String,
    district_path: Option<String>,
}

/// Main VietGeo client. Supports V1 and V2 API versions.
pub struct VietGeo {
    base: BaseClient,
    cache: GeoCache,
    pub version: ApiVersion,
    pub local: Locale,
    version_config: VersionConfig,
}

impl VietGeo {
    /// Tạo client V1 hoặc V2 với các tùy chọn mặc định.
    pub fn new(version: &str) -> VietGeoResult<Self> {
        Self::with_config(match version {
            "v1" => VietGeoConfig {
                version: ApiVersion::V1,
                ..Default::default()
            },
            "v2" => VietGeoConfig {
                version: ApiVersion::V2,
                ..Default::default()
            },
            _ => {
                return Err(VietGeoError::not_supported("invalid version", version));
            }
        })
    }

    /// Tạo client với cấu hình đầy đủ.
    pub fn with_config(config: VietGeoConfig) -> VietGeoResult<Self> {
        let client_options = VietGeoClientOptions {
            base_url: config.base_url.clone(),
            timeout_secs: config.timeout_secs,
            extra_headers: config.extra_headers.clone(),
        };
        let base = BaseClient::new(&client_options)?;

        let version = config.version;
        let version_config = match version {
            ApiVersion::V1 => VersionConfig {
                version,
                endpoints: VersionEndpoints {
                    provinces: "/api/v1/".to_string(),
                    districts: None,
                    wards: None,
                    ward_path: "/api/v1/w/{code}/path".to_string(),
                    district_path: Some("/api/v1/d/{code}/path".to_string()),
                },
            },
            ApiVersion::V2 => VersionConfig {
                version,
                endpoints: VersionEndpoints {
                    provinces: "/api/v2/".to_string(),
                    districts: None,
                    wards: None,
                    ward_path: "/api/v2/w/{code}/path".to_string(),
                    district_path: None,
                },
            },
        };

        Ok(Self {
            base,
            cache: GeoCache::new(crate::cache::CacheOptions {
                enabled: config.cache,
                ttl_seconds: config.cache_ttl_seconds,
            }),
            version,
            local: config.local,
            version_config,
        })
    }

    /// Lấy toàn bộ cây tỉnh theo phiên bản hiện tại. Có cache.
    ///
    /// Trả về [`ProvinceTree`] để tránh phải deserialize `Value` thủ công.
    pub async fn provinces(&mut self, local: Option<Locale>) -> VietGeoResult<ProvinceTree> {
        let locale = local.unwrap_or(self.local);
        let path = &self.version_config.endpoints.provinces;

        let locale_str = match locale {
            Locale::Vn => "vn",
            Locale::En => "en",
        };

        if let Some(cached) = self.cache.get(path, Some(locale_str)) {
            match self.version {
                ApiVersion::V1 => {
                    let typed: Vec<ProvinceBranchV1> = serde_json::from_value(cached.clone())
                        .map_err(VietGeoError::Serialization)?;
                    return Ok(ProvinceTree::V1(typed));
                }
                ApiVersion::V2 => {
                    let typed: Vec<ProvinceBranchV2> = serde_json::from_value(cached.clone())
                        .map_err(VietGeoError::Serialization)?;
                    return Ok(ProvinceTree::V2(typed));
                }
            }
        }

        let result: Vec<Value> = self.base.get(path, Some(locale)).await?;
        self.cache.set(
            path,
            serde_json::to_value(&result).unwrap(),
            Some(locale_str),
        );

        match self.version {
            ApiVersion::V1 => {
                let typed: Vec<ProvinceBranchV1> = serde_json::from_value(Value::Array(result))
                    .map_err(VietGeoError::Serialization)?;
                Ok(ProvinceTree::V1(typed))
            }
            ApiVersion::V2 => {
                let typed: Vec<ProvinceBranchV2> = serde_json::from_value(Value::Array(result))
                    .map_err(VietGeoError::Serialization)?;
                Ok(ProvinceTree::V2(typed))
            }
        }
    }

    /// Lấy cấp con của tỉnh: huyện (V1) hoặc xã (V2). Có cache.
    pub async fn children(
        &mut self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<ChildrenResult> {
        let locale = local.unwrap_or(self.local);
        let locale_str = match locale {
            Locale::Vn => "vn",
            Locale::En => "en",
        };

        match self.version {
            ApiVersion::V1 => {
                let path = format!("/api/v1/p/{}", urlencoding::encode(code));
                if let Some(cached) = self.cache.get(&path, Some(locale_str)) {
                    let typed: Vec<DistrictBranchV1> = serde_json::from_value(cached.clone())
                        .map_err(VietGeoError::Serialization)?;
                    return Ok(ChildrenResult::V1(typed));
                }
                let result: Vec<DistrictBranchV1> = self.base.get(&path, Some(locale)).await?;
                self.cache.set(
                    &path,
                    serde_json::to_value(&result).unwrap(),
                    Some(locale_str),
                );
                Ok(ChildrenResult::V1(result))
            }
            ApiVersion::V2 => {
                let path = format!("/api/v2/p/{}", urlencoding::encode(code));
                if let Some(cached) = self.cache.get(&path, Some(locale_str)) {
                    let typed: Vec<WardUnit> = serde_json::from_value(cached.clone())
                        .map_err(VietGeoError::Serialization)?;
                    return Ok(ChildrenResult::V2(typed));
                }
                let result: Vec<WardUnit> = self.base.get(&path, Some(locale)).await?;
                self.cache.set(
                    &path,
                    serde_json::to_value(&result).unwrap(),
                    Some(locale_str),
                );
                Ok(ChildrenResult::V2(result))
            }
        }
    }

    /// Lấy đường dẫn tổ tiên cấp xã/phường. Có cache.
    pub async fn path(
        &mut self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<crate::types::AddressPathV1>> {
        let locale = local.unwrap_or(self.local);
        let path = format!("/api/v1/w/{}/path", urlencoding::encode(code));
        let locale_str = match locale {
            Locale::Vn => "vn",
            Locale::En => "en",
        };

        if let Some(cached) = self.cache.get(&path, Some(locale_str)) {
            return serde_json::from_value(cached).map_err(VietGeoError::Serialization);
        }

        let result: Vec<crate::types::AddressPathV1> = self.base.get(&path, Some(locale)).await?;
        self.cache.set(
            &path,
            serde_json::to_value(&result).unwrap(),
            Some(locale_str),
        );
        Ok(result)
    }

    /// Lấy đường dẫn tổ tiên cấp huyện (chỉ V1). Có cache.
    pub async fn district_path(
        &mut self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<crate::types::DistrictPathV1>> {
        if self.version != ApiVersion::V1 {
            return Err(VietGeoError::not_supported(
                "district_path() is only available in V1 API version",
                &self.base.base_url,
            ));
        }

        let locale = local.unwrap_or(self.local);
        let path = format!("/api/v1/d/{}/path", urlencoding::encode(code));
        let locale_str = match locale {
            Locale::Vn => "vn",
            Locale::En => "en",
        };

        if let Some(cached) = self.cache.get(&path, Some(locale_str)) {
            return serde_json::from_value(cached).map_err(VietGeoError::Serialization);
        }

        let result: Vec<crate::types::DistrictPathV1> = self.base.get(&path, Some(locale)).await?;
        self.cache.set(
            &path,
            serde_json::to_value(&result).unwrap(),
            Some(locale_str),
        );
        Ok(result)
    }

    /// Tìm kiếm địa giới theo mã, tên, hoặc slug.
    pub async fn search(
        &mut self,
        keyword: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<UnitMatch>> {
        let locale = local.unwrap_or(self.local);

        // Đảm bảo có dữ liệu tỉnh trong cache
        let tree = self.provinces(Some(locale)).await?;

        match tree {
            ProvinceTree::V1(provinces) => Ok(search_units(&provinces, keyword, ApiVersion::V1)),
            ProvinceTree::V2(provinces) => {
                // Flatten V2 provinces + wards for search
                let mut all_units: Vec<UnitMatch> = Vec::new();
                for p in &provinces {
                    all_units.push(UnitMatch {
                        code: p.code.clone(),
                        name: p.name.clone(),
                        full_name: p.full_name.clone(),
                        type_label: p.type_label.clone(),
                        slug: p.slug.clone(),
                        level: "province".to_string(),
                        version: ApiVersion::V2,
                    });
                    for w in &p.wards {
                        all_units.push(UnitMatch {
                            code: w.code.clone(),
                            name: w.name.clone(),
                            full_name: w.full_name.clone(),
                            type_label: w.type_label.clone(),
                            slug: w.slug.clone(),
                            level: "ward".to_string(),
                            version: ApiVersion::V2,
                        });
                    }
                }
                let kw = keyword.trim();
                let results: Vec<UnitMatch> = all_units
                    .into_iter()
                    .filter(|u| {
                        u.code == kw
                            || crate::search::matches(&u.name, kw)
                            || crate::search::matches(&u.full_name, kw)
                            || crate::search::matches(&u.slug, kw)
                    })
                    .collect();
                Ok(results)
            }
        }
    }

    /// Lấy thông tin đơn vị hành chính theo mã.
    pub async fn get_unit(
        &mut self,
        code: &str,
        local: Option<Locale>,
    ) -> VietGeoResult<Option<UnitMatch>> {
        let locale = local.unwrap_or(self.local);

        let tree = self.provinces(Some(locale)).await?;

        match tree {
            ProvinceTree::V1(provinces) => Ok(get_unit_by_code(&provinces, code)),
            ProvinceTree::V2(provinces) => Ok(get_unit_by_code_v2(&provinces, code)),
        }
    }

    /// Chuyển đổi địa chỉ giữa V1 và V2.
    ///
    /// `body` phải khớp với `from`: nếu `from` là `V1`, body phải là `OldAddressRequest`;
    /// nếu `from` là `V2`, body phải là `NewAddressRequest`.
    pub async fn convert(
        &mut self,
        body: Value,
        from: ApiVersion,
        to: ApiVersion,
        local: Option<Locale>,
    ) -> VietGeoResult<Vec<ConversionAddress>> {
        let (from, to) = resolve_conversion_options(&ConversionOptions { from, to })
            .map_err(|e| VietGeoError::not_supported(&e, &self.base.base_url))?;
        let locale = local.unwrap_or(self.local);

        match (from, to) {
            (ApiVersion::V1, ApiVersion::V2) => {
                let request: OldAddressRequest =
                    serde_json::from_value(body).map_err(VietGeoError::Serialization)?;
                let request = build_old_to_new(&request, &ConversionOptions { from, to });
                self.base
                    .post("/api/cv/old-to-new", &request, Some(locale))
                    .await
            }
            (ApiVersion::V2, ApiVersion::V1) => {
                let request: NewAddressRequest =
                    serde_json::from_value(body).map_err(VietGeoError::Serialization)?;
                let request = build_new_to_old(&request, &ConversionOptions { from, to });
                self.base
                    .post("/api/cv/new-to-old", &request, Some(locale))
                    .await
            }
            _ => Err(VietGeoError::not_supported(
                "conversion not supported",
                &self.base.base_url,
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_config_v1() {
        let config = VietGeoConfig {
            version: ApiVersion::V1,
            ..Default::default()
        };
        assert_eq!(config.version, ApiVersion::V1);
    }

    #[test]
    fn version_config_v2() {
        let config = VietGeoConfig {
            version: ApiVersion::V2,
            ..Default::default()
        };
        assert_eq!(config.version, ApiVersion::V2);
    }
}
