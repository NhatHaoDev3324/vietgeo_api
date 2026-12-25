# vietgeo — VietGeo API SDK for Rust

Official client for the [VietGeo Public API](https://github.com/NhatHaoDev3324/vietgeo_api) — a read-only REST API for Vietnamese administrative units (v1 before 01/07/2025, v2 from 01/07/2025) and address conversion between the two versions.

**Easy:** `VietGeoV1::new()?` and call — no configuration, no API key.  
**Fast:** a thin `reqwest` client that talks directly to the REST API — no hidden cache, no state.  
**Simple:** one method maps to exactly one endpoint; responses are ready-to-use Rust structs.

## Installation

```toml
[dependencies]
vietgeo = "0.1"
tokio = { version = "1", features = ["full"] }
```

Or:

```sh
cargo add vietgeo
```

The client always uses `https://api.vietgeo.vn` with a 10-second timeout.

## Quick start

```rust
use vietgeo::{VietGeoV1, VietGeoV2, types::Locale};

#[tokio::main]
async fn main() -> vietgeo::VietGeoResult<()> {
    // v1: 3 levels — province → district → ward (before 01/07/2025)
    let v1 = VietGeoV1::new()?;
    let provinces = v1.tree(Some(Locale::Vn)).await?;
    let districts = v1.get_district("01", None).await?;

    // v2: 2 levels — province → ward (from 01/07/2025)
    let v2 = VietGeoV2::new()?;
    let provinces_v2 = v2.tree(Some(Locale::En)).await?;
    let wards = v2.get_ward("79", None).await?;

    Ok(())
}
```

## Choose an API version

| Type | Structure | Use for |
|---|---|---|
| `VietGeoV1` | 3 levels: province → district → ward | Data before 01/07/2025 |
| `VietGeoV2` | 2 levels: province → ward | Data from 01/07/2025 |

Every method accepts `local: Option<Locale>`: `Some(Locale::Vn)`, `Some(Locale::En)`, or `None` to let the API use its default (`vn`).

## VietGeoV1

| Method | Endpoint | Returns |
|---|---|---|
| `tree(local)` | `GET /api/v1/` | `VietGeoResult<Vec<ProvinceBranchV1>>` |
| `get_province(local)` | `GET /api/v1/` | `VietGeoResult<Vec<ProvinceBranchV1>>` (alias of `tree`) |
| `get_district(code, local)` | `GET /api/v1/p/{code}` | `VietGeoResult<Vec<DistrictBranchV1>>` |
| `get_ward(code, local)` | `GET /api/v1/w/{code}/path` | `VietGeoResult<Vec<AddressPathV1>>` |
| `get_district_path(code, local)` | `GET /api/v1/d/{code}/path` | `VietGeoResult<Vec<DistrictPathV1>>` |
| `get_ward_path(code, local)` | `GET /api/v1/w/{code}/path` | `VietGeoResult<Vec<AddressPathV1>>` |
| `convert_v1_to_v2(body, local)` | `POST /api/cv/old-to-new` | `VietGeoResult<Vec<ConversionAddress>>` |

```rust
use vietgeo::{VietGeoV1, types::{Locale, OldAddressRequest}};

let v1 = VietGeoV1::new()?;

let tree = v1.tree(Some(Locale::Vn)).await?;
let districts = v1.get_district("01", None).await?;
let ward_path = v1.get_ward("00016", None).await?;
let district_path = v1.get_district_path("001", None).await?;

let targets = v1
    .convert_v1_to_v2(
        &OldAddressRequest {
            province_code: "01".to_string(),
            district_code: "001".to_string(),
            ward_code: "00016".to_string(),
        },
        Some(Locale::Vn),
    )
    .await?;
```

`OldAddressRequest` requires all of `province_code`, `district_code`, and `ward_code`.

## VietGeoV2

| Method | Endpoint | Returns |
|---|---|---|
| `tree(local)` | `GET /api/v2/` | `VietGeoResult<Vec<ProvinceBranchV2>>` |
| `get_province(local)` | `GET /api/v2/` | `VietGeoResult<Vec<ProvinceBranchV2>>` (alias of `tree`) |
| `get_ward(code, local)` | `GET /api/v2/p/{code}` | `VietGeoResult<Vec<WardUnit>>` |
| `get_ward_path(code, local)` | `GET /api/v2/w/{code}/path` | `VietGeoResult<Vec<AddressPathV2>>` |
| `convert_v2_to_v1(body, local)` | `POST /api/cv/new-to-old` | `VietGeoResult<Vec<ConversionAddress>>` |

```rust
use vietgeo::{VietGeoV2, types::{Locale, NewAddressRequest}};

let v2 = VietGeoV2::new()?;

let tree = v2.tree(Some(Locale::En)).await?;
let wards = v2.get_ward("79", None).await?;
let path = v2.get_ward_path("26734", None).await?;

let back = v2
    .convert_v2_to_v1(
        &NewAddressRequest {
            province_code: "01".to_string(),
            ward_code: "26734".to_string(),
        },
        None,
    )
    .await?;
```

## Main types

```rust
pub struct UnitFields {
    pub code: String,
    pub name: String,
    pub full_name: String,
    pub type_label: String, // corresponds to JSON field "type"
    pub slug: String,
}

pub struct ProvinceBranchV1 {
    pub code: String,
    pub name: String,
    pub full_name: String,
    pub type_label: String,
    pub slug: String,
    pub districts: Vec<DistrictBranchV1>, // each district has wards: Vec<WardUnit>
}

pub struct ProvinceBranchV2 {
    pub code: String,
    pub name: String,
    pub full_name: String,
    pub type_label: String,
    pub slug: String,
    pub wards: Vec<WardUnit>,
}

pub struct AddressPathV1 {
    pub province: ProvinceUnit,
    pub district: DistrictUnit,
    pub ward: Option<WardUnit>,
}

pub struct DistrictPathV1 {
    pub province: ProvinceUnit,
    pub district: DistrictUnit,
}

pub struct AddressPathV2 {
    pub province: ProvinceUnit,
    pub ward: WardUnit,
}

pub struct ConversionAddress {
    pub province: ProvinceUnit,
    pub district: Option<DistrictUnit>,
    pub ward: Option<WardUnit>,
}
```

All types live under `vietgeo::types`:

```rust
use vietgeo::types::{
    ProvinceUnit, DistrictUnit, WardUnit,
    ProvinceBranchV1, ProvinceBranchV2,
    DistrictBranchV1, DistrictPathV1,
    AddressPathV1, AddressPathV2,
    ConversionAddress,
    OldAddressRequest, NewAddressRequest,
    Locale,
};
```

## Error handling

Every call returns `VietGeoResult<T> = Result<T, VietGeoError>`:

```rust
use vietgeo::VietGeoError;

match v1.tree(None).await {
    Ok(tree) => { /* ... */ }
    Err(VietGeoError::Api { status, code, message, .. }) => {
        // API error: status, code, message
    }
    Err(VietGeoError::Network(e)) => {
        // network failure / timeout
    }
    Err(VietGeoError::Serialization(e)) => {
        // JSON parse failure
    }
    Err(VietGeoError::NotSupported { message, .. }) => {
        // method not supported
    }
}
```

`VietGeoError::Api` carries `status`, `code`, `message`, `errors`, and `url`.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo test --locked --all-features --doc
cargo build --locked --release
```

Source layout: `src/client.rs` (v1/v2 clients), `src/errors.rs`, `src/types.rs`, `src/lib.rs`.

- Repository: https://github.com/NhatHaoDev3324/vietgeo_api
- SDK location: `sdk/rust/`
- OpenAPI: `openapi/vietgeo.openapi.yaml`
- API docs: `docs/api/v1.md`, `docs/api/v2.md`, `docs/api/conversion.md`

## License

MIT. See [LICENSE](LICENSE).
