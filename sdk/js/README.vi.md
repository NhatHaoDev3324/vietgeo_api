<p align="center">
  <img src="https://pub-ebc14eea0f6748999d4ff569cb1eef51.r2.dev/img/4cOLJDRk78twh2D7XY308iDRuL57jpTSSkPe1kUWWQ02Xvgaf6kH38va0rGm.png" alt="VietGeo" width="640">
</p>

<p align="center"><strong>Vietnamese Geography, Simplified.</strong></p>

<p align="center">
  <a href="https://www.npmjs.com/package/vietgeo"><img src="https://img.shields.io/npm/v/vietgeo" alt="Phiên bản npm"></a>
  <a href="https://github.com/NhatHaoDev3324/vietgeo_api/blob/main/sdk/js/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="Giấy phép MIT"></a>
</p>

[English](./README.md) | [Tiếng Việt](./README.vi.md)

## Tính năng

- **Hai danh mục hành chính:** `VietGeoV1` dùng mô hình cấp tỉnh → cấp huyện → cấp xã trước ngày 1/7/2025; `VietGeoV2` dùng mô hình cấp tỉnh → cấp xã từ ngày đó.
- **Tra cứu song ngữ:** Duyệt cây đơn vị hành chính hoặc tra các cấp cha của một đơn vị bằng tiếng Việt (`vn`, mặc định) hoặc tiếng Anh (`en`).
- **Chuyển đổi địa chỉ hai chiều:** Chuyển đổi giữa V1 và V2 bằng mã đơn vị hành chính. Một lần chuyển đổi có thể trả về nhiều địa chỉ đích.
- **Hoạt động ngoại tuyến:** Dữ liệu được đóng gói sẵn. Các phương thức chạy đồng bộ, không cần kết nối mạng, khóa API hay khởi tạo client.

## Cài đặt

Chọn lệnh theo trình quản lý gói bạn dùng:

```bash
# npm
npm install vietgeo

# yarn
yarn add vietgeo

# pnpm
pnpm add vietgeo

# bun
bun add vietgeo
```

## Bắt đầu nhanh

Tra một đơn vị cấp xã và tỉnh mà đơn vị đó trực thuộc trong V2, sau đó chuyển một địa chỉ từ V1 sang V2:

```typescript
import { VietGeoV1, VietGeoV2 } from "vietgeo";

const { province, ward } = VietGeoV2.getWardPath("00004");
console.log(ward.full_name, province.full_name);

const { status, targets } = VietGeoV1.convertV1ToV2({
  province_code: "01",
  ward_code: "00016",
});
console.log(status, targets);
```

Giữ mã đơn vị hành chính ở dạng chuỗi để không mất các số 0 ở đầu.

## Tài liệu

Xem [tài liệu dành cho nhà phát triển](https://vietgeo.vn/docs) để tra cứu API của SDK và đọc hướng dẫn tích hợp.

## Yêu cầu

- **Node.js 18+**, **Bun 1.0+** hoặc ứng dụng trình duyệt dùng bundler hỗ trợ ESM.
- Dùng `import` theo chuẩn ES module. Trên Node.js, dùng tệp `.mjs` hoặc đặt `"type": "module"` trong `package.json`. Không hỗ trợ CommonJS `require()`.
- Gói đã bao gồm khai báo kiểu TypeScript.

## Đóng góp

Báo lỗi qua [GitHub Issues](https://github.com/NhatHaoDev3324/vietgeo_api/issues), kèm ví dụ tối giản tái hiện lỗi. Để gửi bản sửa lỗi, chạy `bun run sdk:js:check` từ thư mục gốc của kho mã nguồn rồi mở pull request vào nhánh `main`.

## Giấy phép

Mã nguồn SDK dùng [giấy phép MIT](https://github.com/NhatHaoDev3324/vietgeo_api/blob/main/sdk/js/LICENSE). Dữ liệu V2 đi kèm dùng giấy phép CC BY 4.0; xem [nguồn dữ liệu và thông tin ghi công](https://github.com/NhatHaoDev3324/vietgeo_api#data-license).
