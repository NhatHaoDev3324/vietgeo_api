<p align="center">
  <img src="https://pub-ebc14eea0f6748999d4ff569cb1eef51.r2.dev/img/4cOLJDRk78twh2D7XY308iDRuL57jpTSSkPe1kUWWQ02Xvgaf6kH38va0rGm.png" alt="VietGeo" width="640">
</p>

<p align="center"><strong>Vietnamese Geography, Simplified.</strong></p>

<p align="center">
  <a href="https://crates.io/crates/vietgeo"><img src="https://img.shields.io/crates/v/vietgeo" alt="crates.io version"></a>
  <a href="https://github.com/NhatHaoDev3324/vietgeo_api/blob/main/sdk/rust/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>

[English](./README.md) | [Tiếng Việt](./README.vi.md)

## Features

- **Two Vietnamese administrative catalogs:** `VietGeoV1` covers the province → district → commune-level structure before July 1, 2025; `VietGeoV2` covers the province → commune-level structure from that date.
- **Localized lookups:** Browse the administrative hierarchy or look up a unit's parent chain in Vietnamese (`None`, the default) or English (`Some(Locale::En)`).
- **Bidirectional address conversion:** Convert between V1 and V2 using administrative codes. A conversion can return multiple destinations.
- **Offline by design:** Data ships with the crate. All functions are synchronous and need no HTTP client, async runtime, or API key.

## Installation

```bash
cargo add vietgeo
```

## Quick Start

Look up a ward and its province in V2, then convert a V1 address to V2:

```rust
use vietgeo::{OldAddressRequest, VietGeoError, VietGeoV1, VietGeoV2};

fn main() -> Result<(), VietGeoError> {
    let path = VietGeoV2::get_ward_path("00004", None)?;
    println!("{}, {}", path.ward.full_name, path.province.full_name);

    let address = OldAddressRequest {
        province_code: "01".into(),
        district_code: None,
        ward_code: Some("00016".into()),
    };
    let conversion = VietGeoV1::convert_v1_to_v2(&address, None)?;
    println!("{:?}: {}", conversion.status, conversion.targets.len());
    Ok(())
}
```

Keep administrative codes as strings to preserve leading zeros.

## Documentation

See the [Developer Documentation](https://vietgeo.vn/docs) for integration guides and the [Rust API reference on docs.rs](https://docs.rs/vietgeo/latest/vietgeo/) for public types and function signatures.

## Requirements

- **Rust 1.88 or later** with Cargo. The crate uses Rust Edition 2024 and let-chain syntax.

## Contributing

Report bugs in [GitHub Issues](https://github.com/NhatHaoDev3324/vietgeo_api/issues) with a minimal reproduction. To submit a fix, run `bun run sdk:rust:check` from the repository root and open a pull request against `main`.

## License

The SDK code is [MIT licensed](https://github.com/NhatHaoDev3324/vietgeo_api/blob/main/sdk/rust/LICENSE). The bundled V2 data is licensed under CC BY 4.0; see the [data sources and attribution](https://github.com/NhatHaoDev3324/vietgeo_api#data-license).
