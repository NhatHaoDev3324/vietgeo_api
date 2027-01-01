<p align="center">
  <img src="https://pub-ebc14eea0f6748999d4ff569cb1eef51.r2.dev/img/4cOLJDRk78twh2D7XY308iDRuL57jpTSSkPe1kUWWQ02Xvgaf6kH38va0rGm.png" alt="VietGeo" width="640">
</p>

<p align="center"><strong>Vietnamese Geography, Simplified.</strong></p>

<p align="center">
  <a href="https://crates.io/crates/vietgeo"><img src="https://img.shields.io/crates/v/vietgeo" alt="Phiên bản trên crates.io"></a>
  <a href="https://github.com/NhatHaoDev3324/vietgeo_api/blob/main/sdk/rust/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="Giấy phép MIT"></a>
</p>

[English](./README.md) | [Tiếng Việt](./README.vi.md)

## Tính năng

- **Hai danh mục hành chính Việt Nam:** `VietGeoV1` dùng mô hình cấp tỉnh → cấp huyện → cấp xã trước ngày 1/7/2025; `VietGeoV2` dùng mô hình cấp tỉnh → cấp xã từ ngày đó.
- **Tra cứu song ngữ:** Duyệt cây đơn vị hành chính hoặc tra các cấp cha của một đơn vị bằng tiếng Việt (`None`, mặc định) hoặc tiếng Anh (`Some(Locale::En)`).
- **Chuyển đổi địa chỉ hai chiều:** Chuyển đổi giữa V1 và V2 bằng mã đơn vị hành chính. Một lần chuyển đổi có thể trả về nhiều địa chỉ đích.
- **Hoạt động ngoại tuyến:** Dữ liệu được đóng gói sẵn. Mọi hàm chạy đồng bộ, không cần HTTP client, môi trường thực thi bất đồng bộ hay khóa API.

## Cài đặt

```bash
cargo add vietgeo
```

## Bắt đầu nhanh

Tra cứu đơn vị cấp xã và tỉnh tương ứng trong V2, sau đó chuyển một địa chỉ từ V1 sang V2:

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

Giữ mã đơn vị hành chính ở dạng chuỗi để không mất các số 0 ở đầu.

## Tài liệu

Xem [tài liệu dành cho nhà phát triển](https://vietgeo.vn/docs) để đọc hướng dẫn tích hợp và [tài liệu API Rust trên docs.rs](https://docs.rs/vietgeo/latest/vietgeo/) để tra cứu kiểu dữ liệu công khai và chữ ký hàm.

## Yêu cầu

- **Rust 1.88 trở lên**, kèm Cargo. Crate dùng Rust Edition 2024 và cú pháp let-chain.

## Đóng góp

Báo lỗi qua [GitHub Issues](https://github.com/NhatHaoDev3324/vietgeo_api/issues), kèm ví dụ tối giản tái hiện lỗi. Để gửi bản sửa lỗi, chạy `bun run sdk:rust:check` từ thư mục gốc của kho mã nguồn rồi mở pull request vào nhánh `main`.

## Giấy phép

Mã nguồn SDK dùng [giấy phép MIT](https://github.com/NhatHaoDev3324/vietgeo_api/blob/main/sdk/rust/LICENSE). Dữ liệu V2 đi kèm dùng giấy phép CC BY 4.0; xem [nguồn dữ liệu và thông tin ghi công](https://github.com/NhatHaoDev3324/vietgeo_api#data-license).
