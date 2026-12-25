//! Logic riêng cho phiên bản V2 (tỉnh → xã).

use crate::types::ApiVersion;

#[allow(dead_code)]
pub const VERSION: ApiVersion = ApiVersion::V2;

/// Đường dẫn endpoint cho V2.
#[allow(dead_code)]
pub mod endpoints {
    pub const PROVINCES: &str = "/api/v2/";

    #[allow(dead_code)]
    pub fn wards(code: &str) -> String {
        format!("/api/v2/p/{}", urlencoding::encode(code))
    }

    #[allow(dead_code)]
    pub fn ward_path(code: &str) -> String {
        format!("/api/v2/w/{}/path", urlencoding::encode(code))
    }
}
