//! SDK VietGeo đọc danh mục và chuyển đổi địa chỉ hoàn toàn offline.
//!
//! ```
//! use vietgeo::{Locale, VietGeoV1};
//!
//! let wards = VietGeoV1::get_ward("001", None).unwrap();
//! assert_eq!(wards[0].code, "00001");
//! let provinces = VietGeoV1::get_province(Some(Locale::En));
//! assert_eq!(provinces[0].name, "Ha Noi");
//! ```

mod errors;
mod offline;
pub mod types;

/// Danh mục ba cấp trước ngày 01/07/2025.
#[allow(non_snake_case)]
#[path = "v1.rs"]
pub mod VietGeoV1;

/// Danh mục hai cấp từ ngày 01/07/2025.
#[allow(non_snake_case)]
#[path = "v2.rs"]
pub mod VietGeoV2;

pub use errors::{VietGeoError, VietGeoResult};
pub use types::*;
