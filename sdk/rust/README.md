# VietGeo for Rust

Look up Vietnamese administrative units and convert addresses offline. The crate includes two catalogs:

- `VietGeoV1`: before July 1, 2025 (province → district → ward).
- `VietGeoV2`: from July 1, 2025 (province → ward).

All calls are synchronous. No API key, HTTP client, async runtime, or client setup is required.

## Install

```sh
cargo add vietgeo
```

The crate uses Rust edition 2024. See [docs.rs/vietgeo](https://docs.rs/vietgeo) for the API types and signatures.

## Quick start

```rust
use vietgeo::{Locale, VietGeoError, VietGeoV1, VietGeoV2};

fn main() -> Result<(), VietGeoError> {
    let districts = VietGeoV1::get_district("01", None)?;
    let wards = VietGeoV2::get_ward("01", Some(Locale::En))?;
    let path = VietGeoV2::get_ward_path("00004", None)?;

    println!("{}; {}", districts[0].full_name, wards[0].full_name);
    println!("{}, {}", path.ward.full_name, path.province.full_name);
    Ok(())
}
```

Keep codes as strings to preserve leading zeroes: province `"01"`, district `"001"`, ward `"00004"`. Pass `None` for Vietnamese or `Some(Locale::En)` for English.

## API reference

### `VietGeoV1`

| Function | Returns |
| --- | --- |
| `tree(locale)` | Provinces with nested `districts` and `wards` |
| `get_province(locale)` | Flat list of provinces |
| `get_district(province, locale)` | Districts under a province code or slug |
| `get_ward(district, locale)` | Wards under a district code or slug |
| `get_district_path(code, locale)` | `DistrictPathV1`: province and district |
| `get_ward_path(code, locale)` | `AddressPathV1`: province, district, and ward |
| `convert_v1_to_v2(&address, locale)` | `ConversionResult` |

### `VietGeoV2`

| Function | Returns |
| --- | --- |
| `tree(locale)` | Provinces with nested `wards` |
| `get_province(locale)` | Flat list of provinces |
| `get_ward(province, locale)` | Wards under a province code or slug |
| `get_ward_path(code, locale)` | `AddressPathV2`: province and ward |
| `convert_v2_to_v1(&address, locale)` | `ConversionResult` |

`tree` and `get_province` return a `Vec` directly. All other functions return a `VietGeoResult<T>`.

Path functions accept codes only. For child lists, slugs use the selected locale. If a slug matches multiple parents, their children are combined and sorted by code; use a code to select one parent. An existing parent with no children returns an empty `Vec`.

Each unit has `code`, `name`, `full_name`, `type_label`, and `slug`. `type_label` is a localized display label, such as `"Phường"` or `"Ward"`, not a machine key.

## Convert an address

```rust
use vietgeo::{NewAddressRequest, OldAddressRequest, VietGeoError, VietGeoV1, VietGeoV2};

fn main() -> Result<(), VietGeoError> {
    let forward = VietGeoV1::convert_v1_to_v2(
        &OldAddressRequest {
            province_code: "01".into(),
            district_code: None,
            ward_code: Some("00016".into()),
        },
        None,
    )?;

    let reverse = VietGeoV2::convert_v2_to_v1(
        &NewAddressRequest {
            province_code: "01".into(),
            ward_code: "00004".into(),
        },
        None,
    )?;

    println!("{:?}: {:?}", forward.status, forward.targets);
    println!("{:?}: {:?}", reverse.status, reverse.targets);
    Ok(())
}
```

`OldAddressRequest` requires a province code and takes optional district and ward codes. `NewAddressRequest` requires both province and ward codes. Supply codes from the source catalog. Each target contains a `province` and optional `district` and `ward` fields.

| `ConversionStatus` | Meaning |
| --- | --- |
| `Mapped` | The bundled data contains a complete mapping. |
| `NoMapping` | No mapping is available; `targets` is empty. |
| `Incomplete` | The mapping is partial; `targets` contains only known destinations. |

Do not assume a conversion has exactly one target. The SDK does not infer missing mappings from names or boundaries.

## Handle errors

- `VietGeoError::Validation { field, message }`: malformed input or mismatched codes (for example, a ward outside the given province).
- `VietGeoError::NotFound { code }`: a well-formed code or slug is not in the catalog.

A valid address with no conversion returns `Ok` with status `NoMapping`, not an error.

## Data and license

The catalog snapshot is bundled with each release. Upgrade `vietgeo` to get a newer snapshot; the SDK never downloads updates at runtime.

The SDK is MIT-licensed. See the [data sources and terms](https://github.com/NhatHaoDev3324/vietgeo_api#data-license) for the bundled data.
