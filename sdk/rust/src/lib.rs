//! VietGeo Public API client SDK for Rust.
//!
//! A standalone Rust client library that calls the VietGeo Public REST API
//! over HTTP. It is not the backend VietGeo service.
//!
//! # Example
//!
//! ```no_run
//! use vietgeo::VietGeoClient;
//!
//! #[tokio::main]
//! async fn main() -> vietgeo::VietGeoResult<()> {
//!     let client = VietGeoClient::new()?;
//!     let provinces = client.get_tree_v1(Some(vietgeo::types::Locale::Vn)).await?;
//!     for province in provinces {
//!         println!("{} ({})", province.name, province.code);
//!     }
//!     Ok(())
//! }
//! ```

pub mod client;
pub mod errors;
pub mod types;

pub use client::VietGeoClient;
pub use client::VietGeoClientOptions;
pub use errors::VietGeoError;
pub use errors::VietGeoResult;
pub use types::*;
