//! VietGeo Public API client SDK for Rust.
//!
//! A standalone Rust client library that calls the VietGeo Public REST API
//! over HTTP. It is not the backend VietGeo service.
//!
//! # Example
//!
//! ```no_run
//! use vietgeo::{VietGeoV1, types::Locale};
//!
//! #[tokio::main]
//! async fn main() -> vietgeo::VietGeoResult<()> {
//!     let v1 = VietGeoV1::new()?;
//!     let provinces = v1.get_province(Some(Locale::Vn)).await?;
//!     for province in provinces {
//!         println!("{} ({})", province.name, province.code);
//!     }
//!     Ok(())
//! }
//! ```

pub(crate) mod client;
pub(crate) mod errors;
pub mod types;

pub use client::{VietGeoV1, VietGeoV2};
pub use errors::VietGeoError;
pub use errors::VietGeoResult;
pub use types::*;
