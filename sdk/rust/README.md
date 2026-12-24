# vietgeo — VietGeo Public API SDK for Rust

[![crates.io](https://img.shields.io/crates/v/vietgeo.svg)](https://crates.io/crates/vietgeo)
[![docs.rs](https://img.shields.io/docsrs/vietgeo)](https://docs.rs/vietgeo)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-1.100+-blue)](https://www.rust-lang.org/)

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
use vietgeo::{VietGeoV1, VietGeoV2, VietGeoClient, types::Locale};

#[tokio::main]
async fn main() -> vietgeo::VietGeoResult<()> {
    // v1: 3 cấp (tỉnh → huyện → xã), trước 01/07/2025
    let v1 = VietGeoV1::new()?;
    let tree = v1.tree(Some(Locale::Vn)).await?;
    for province in &tree {
        println!("{} ({})", province.name, province.code);
    }

    // Huyện thuộc tỉnh (v1)
    let districts = v1.children("01", None).await?;

    // Chuỗi tổ tiên cấp xã (v1)
    let path = v1.ward_path("00016", None).await?;

    // v2: 2 cấp (tỉnh → xã), từ 01/07/2025
    let v2 = VietGeoV2::new()?;
    let tree = v2.tree(Some(Locale::En)).await?;

    // Xã thuộc tỉnh (v2)
    let wards = v2.children("01", None).await?;

    // Chuyển địa chỉ (cần VietGeoClient)
    let client = VietGeoClient::new()?;
    let targets = client.convert_old_to_new(
        &vietgeo::types::OldAddressRequest {
            province_code: "01".to_string(),
            district_code: None,
            ward_code: Some("00016".to_string()),
        },
        None,
    ).await?;

    Ok(())
}
```

## Tùy chọn client

```rust
use vietgeo::VietGeoClientOptions;

let options = VietGeoClientOptions {
    base_url: "http://127.0.0.1:3000".to_string(),
    timeout_secs: 5,
    extra_headers: Default::default(),
};
let client = VietGeoClient::with_options(options)?;
```

## Cấu trúc client

| Class | Mô tả |
|-------|-------|
| `VietGeoV1` | API phiên bản v1 (tỉnh → huyện → xã) |
| `VietGeoV2` | API phiên bản v2 (tỉnh → xã) |
| `VietGeoClient` | Endpoint chung (`/`, `/health`, `/ready`) + chuyển đổi địa chỉ |

### VietGeoV1 / VietGeoV2

| Method | V1 endpoint | V2 endpoint |
|--------|-------------|-------------|
| `tree(local?)` | `GET /api/v1/` | `GET /api/v2/` |
| `children(code, local?)` | `GET /api/v1/p/{code}` → huyện | `GET /api/v2/p/{code}` → xã |
| `district_path(code, local?)` | `GET /api/v1/d/{code}/path` | — |
| `ward_path(code, local?)` | `GET /api/v1/w/{code}/path` | `GET /api/v2/w/{code}/path` |

### VietGeoClient

| Method | Endpoint | Mô tả |
|--------|----------|-------|
| `home()` | `GET /` | Trang chủ |
| `health()` | `GET /health` | Liveness check |
| `ready()` | `GET /ready` | Readiness check |
| `convert_old_to_new(body, local?)` | `POST /api/cv/old-to-new` | Chuyển v1 → v2 |
| `convert_new_to_old(body, local?)` | `POST /api/cv/new-to-old` | Chuyển v2 → v1 |

## Xử lý lỗi

Tất cả lỗi được ném dưới dạng `VietGeoError`:

```rust
use vietgeo::VietGeoError;

match client.v1.tree(None).await {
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
}
```

## Types

Tất cả types được export từ `vietgeo::types`:

```rust
use vietgeo::types::{
    ProvinceUnit, DistrictUnit, WardUnit,
    ProvinceBranchV1, ProvinceBranchV2,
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
