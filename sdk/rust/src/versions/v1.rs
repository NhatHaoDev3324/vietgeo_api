//! Logic riêng cho phiên bản V1 (tỉnh → huyện → xã).

use crate::types::ApiVersion;

#[allow(dead_code)]
pub const VERSION: ApiVersion = ApiVersion::V1;

/// Đường dẫn endpoint cho V1.
#[allow(dead_code)]
pub mod endpoints {
    pub const PROVINCES: &str = "/api/v1/";

    #[allow(dead_code)]
    pub fn districts(code: &str) -> String {
        format!("/api/v1/p/{}", urlencoding::encode(code))
    }

    #[allow(dead_code)]
    pub fn ward_path(code: &str) -> String {
        format!("/api/v1/w/{}/path", urlencoding::encode(code))
    }

    #[allow(dead_code)]
    pub fn district_path(code: &str) -> String {
        format!("/api/v1/d/{}/path", urlencoding::encode(code))
    }
}
