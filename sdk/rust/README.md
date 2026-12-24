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
use vietgeo::{VietGeoClient, types::Locale};

#[tokio::main]
async fn main() -> vietgeo::VietGeoResult<()> {
    let client = VietGeoClient::new()?;

    // Toàn bộ cây v1 (tỉnh → huyện → xã)
    let provinces = client.get_tree_v1(Some(Locale::Vn)).await?;
    for province in &provinces {
        println!("{} ({})", province.name, province.code);
    }

    // Cây v2, tiếng Anh
    let provinces_en = client.get_tree_v2(Some(Locale::En)).await?;

    // Các huyện thuộc Hà Nội (mã hoặc slug)
    let districts = client.get_province_children_v1("01", None).await?;

    // Chuỗi tổ tiên của xã
    let path = client.get_ward_path_v1("00008", None).await?;

    // Chuyển địa chỉ v1 → v2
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

## Xử lý lỗi

Tất cả lỗi được ném dưới dạng `VietGeoError`:

```rust
use vietgeo::VietGeoError;

match client.get_tree_v1(None).await {
    Ok(provinces) => { /* ... */ }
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

## Endpoint được hỗ trợ

| Phương thức | Endpoint API | Mô tả |
|---|---|---|
| `get_home()` | `GET /` | Trang chủ |
| `get_health()` | `GET /health` | Liveness |
| `get_ready()` | `GET /ready` | Readiness |
| `get_tree_v1(local)` | `GET /api/v1/` | Toàn bộ cây v1 |
| `get_province_children_v1(code, local)` | `GET /api/v1/p/{code}` | Huyện thuộc tỉnh v1 |
| `get_district_children_v1(code, local)` | `GET /api/v1/d/{code}` | Xã thuộc huyện v1 |
| `get_district_path_v1(code, local)` | `GET /api/v1/d/{code}/path` | Chuỗi cha cấp huyện v1 |
| `get_ward_path_v1(code, local)` | `GET /api/v1/w/{code}/path` | Chuỗi cha cấp xã v1 |
| `get_tree_v2(local)` | `GET /api/v2/` | Toàn bộ cây v2 |
| `get_province_children_v2(code, local)` | `GET /api/v2/p/{code}` | Xã thuộc tỉnh v2 |
| `get_ward_path_v2(code, local)` | `GET /api/v2/w/{code}/path` | Chuỗi cha cấp xã v2 |
| `convert_old_to_new(body, local)` | `POST /api/cv/old-to-new` | Chuyển v1 → v2 |
| `convert_new_to_old(body, local)` | `POST /api/cv/new-to-old` | Chuyển v2 → v1 |

Tham số `local: Option<Locale>` mặc định là `None` (API sẽ dùng `vn`).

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
