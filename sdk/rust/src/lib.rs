//! VietGeo Public API client SDK for Rust.
//!
//! A standalone Rust client library that calls the VietGeo Public REST API
//! over HTTP. It is not the backend VietGeo service.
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

pub(crate) mod cache;
pub(crate) mod client;
pub(crate) mod convert;
pub(crate) mod errors;
pub(crate) mod search;
pub mod types;
pub(crate) mod versions;
pub mod vietgeo;

pub use errors::VietGeoError;
pub use errors::VietGeoResult;
pub use types::*;
pub use vietgeo::VietGeo;
