# vietgeo — VietGeo Public API SDK for Rust

[![crates.io](https://img.shields.io/crates/v/vietgeo.svg)](https://crates.io/crates/vietgeo)
[![docs.rs](https://img.shields.io/docsrs/vietgeo)](https://docs.rs/vietgeo)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.100+-blue.svg)](https://www.rust-lang.org/)

Thư viện client Rust gọi [VietGeo Public API](https://github.com/NhatHaoDev3324/vietgeo_api) — REST API chỉ đọc danh mục đơn vị hành chính Việt Nam (v1 trước 01/07/2025, v2 từ 01/07/2025) và chuyển đổi địa chỉ giữa hai mô hình.

Đây là **thư viện client độc lập**, không phải backend VietGeo. Nó gọi Public REST API qua HTTP.

## Cài đặt

Thêm vào `Cargo.toml`:

```toml
[dependencies]
vietgeo = "0.1"
```

Hoặc:

```sh
cargo add vietgeo
```

## Sử dụng nhanh

```rust
use vietgeo::{VietGeoV1, VietGeoV2, types::{Locale, OldAddressRequest, NewAddressRequest}};

#[tokio::main]
async fn main() -> vietgeo::VietGeoResult<()> {
    // v1: 3 cấp (tỉnh → huyện → xã), trước 01/07/2025
    let v1 = VietGeoV1::new()?;
    let tree = v1.tree(Some(Locale::Vn)).await?;
    let districts = v1.get_district("01", None).await?;
    let ward_path = v1.get_ward("00016", None).await?;
    let converted = v1
        .convert_v1_to_v2(
            &OldAddressRequest {
                province_code: "01".to_string(),
                district_code: "001".to_string(),
                ward_code: "00016".to_string(),
            },
            Some(Locale::Vn),
        )
        .await?;

    // v2: 2 cấp (tỉnh → xã), từ 01/07/2025
    let v2 = VietGeoV2::new()?;
    let tree = v2.get_province(Some(Locale::En)).await?;
    let wards = v2.get_ward("79", None).await?;
    let path = v2.get_ward_path("26734", None).await?;
    let converted_back = v2
        .convert_v2_to_v1(
            &NewAddressRequest {
                province_code: "01".to_string(),
                ward_code: "26734".to_string(),
            },
            None,
        )
        .await?;

    Ok(())
}
```

Không có tuỳ chọn khởi tạo: `VietGeoV1::new()` và `VietGeoV2::new()` dùng cố định `https://api.vietgeo.vn`, timeout 10 giây.

## VietGeoV1 / VietGeoV2

| Method | V1 endpoint | V2 endpoint |
|--------|-------------|-------------|
| `tree(local?)` | `GET /api/v1/` | `GET /api/v2/` |
| `get_province(local?)` | `GET /api/v1/` (alias `tree`) | `GET /api/v2/` (alias `tree`) |
| `get_district(code, local?)` | `GET /api/v1/p/{code}` | — |
| `get_ward(code, local?)` | `GET /api/v1/w/{code}/path` | `GET /api/v2/p/{code}` |
| `get_district_path(code, local?)` | `GET /api/v1/d/{code}/path` | — |
| `get_ward_path(code, local?)` | `GET /api/v1/w/{code}/path` | `GET /api/v2/w/{code}/path` |
| `convert_v1_to_v2(body, local?)` | `POST /api/cv/old-to-new` | — |
| `convert_v2_to_v1(body, local?)` | — | `POST /api/cv/new-to-old` |

## Xử lý lỗi

Tất cả lỗi được trả về dưới dạng `VietGeoError`:

```rust
use vietgeo::VietGeoError;

match v1.tree(None).await {
    Ok(tree) => { /* ... */ }
    Err(VietGeoError::Network(e)) => {
        // Lỗi mạng / timeout
    }
    Err(VietGeoError::Api { status, code, message, .. }) => {
        // Lỗi từ API: status, code (VALIDATION_ERROR, NOT_FOUND, ...)
    }
    Err(VietGeoError::Serialization(e)) => {
        // Lỗi parse JSON
    }
    Err(VietGeoError::NotSupported { message, .. }) => {
        // Method không được hỗ trợ
    }
}
```

## Types

Tất cả types được export từ `vietgeo::types`:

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

## Phát triển

```sh
cargo fmt
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo build --locked --release
```

## Giấy phép

MIT. Xem [LICENSE](LICENSE).

## Liên hệ

- Repository: https://github.com/NhatHaoDev3324/vietgeo_api
- SDK thu tại: `sdk/rust/`
- OpenAPI: `openapi/vietgeo.openapi.yaml`
