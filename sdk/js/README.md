# vietgeo — VietGeo Public API SDK for JavaScript & TypeScript

[![npm version](https://img.shields.io/npm/v/vietgeo.svg)](https://www.npmjs.com/package/vietgeo)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![TypeScript](https://img.shields.io/badge/TypeScript-Strict-blue)](https://www.typescriptlang.org/)

Thư viện client gọi [VietGeo Public API](https://github.com/NhatHaoDev3324/vietgeo_api) — REST API chỉ đọc danh mục đơn vị hành chính Việt Nam (v1 trước 01/07/2025, v2 từ 01/07/2025) và chuyển đổi địa chỉ giữa hai mô hình.

## Cài đặt

```sh
npm install vietgeo
# hoặc
yarn add vietgeo
# hoặc
pnpm add vietgeo
# hoặc
bun add vietgeo
```

npm, Yarn, pnpm và Bun sử dụng chung một package trên npm registry.

## Sử dụng nhanh

```ts
import { VietGeoClient } from 'vietgeo';

const client = new VietGeoClient();

// Toàn bộ cây v1 (tỉnh → huyện → xã)
const provinces = await client.getTreeV1();

// Cây v2 (tỉnh → xã), tiếng Anh
const provincesEn = await client.getTreeV2({ local: 'en' });

// Các huyện thuộc Hà Nội (mã hoặc slug)
const districts = await client.getProvinceChildrenV1('01');
// const districts = await client.getProvinceChildrenV1('ha-noi');

// Chuỗi tổ tiên của xã
const path = await client.getWardPathV1('00008');

// Chuyển địa chỉ v1 → v2
const targets = await client.convertOldToNew({
  province_code: '01',
  ward_code: '00016',
});

// Chuyển địa chỉ v2 → v1
const targets = await client.convertNewToOld({
  province_code: '01',
  ward_code: '00004',
});
```

## Tùy chọn client

```ts
const client = new VietGeoClient({
  baseURL: 'http://127.0.0.1:3000', // local development
  timeoutMs: 5000,
});
```

## Xử lý lỗi

Tất cả lỗi từ API được ném dưới dạng `VietGeoError` hoặc các subclass:

```ts
import {
  VietGeoClient,
  VietGeoValidationError,
  VietGeoNotFoundError,
  VietGeoRateLimitedError,
  VietGeoServerBusyError,
  VietGeoDatasetUnavailableError,
  VietGeoNetworkError,
  isVietGeoError,
} from 'vietgeo';

try {
  const provinces = await client.getTreeV1();
} catch (error) {
  if (error instanceof VietGeoNetworkError) {
    // Lỗi mạng / timeout
  } else if (isVietGeoError(error)) {
    console.log(error.status);   // HTTP status
    console.log(error.code);     // Backend business code (VALIDATION_ERROR, NOT_FOUND, ...)
    console.log(error.errors);   // Chi tiết validation, nếu có
  }
}
```

## Types

Tất cả types được export từ package:

```ts
import type {
  ProvinceUnit, DistrictUnit, WardUnit,
  ProvinceBranchV1, ProvinceBranchV2,
  AddressPathV1, AddressPathV2,
  ConversionAddress,
  OldAddressRequest, NewAddressRequest,
  Locale,
} from 'vietgeo';
```

## Endpoint được hỗ trợ

| Phương thức | Endpoint API | Mô tả |
|---|---|---|
| `getHome()` | `GET /` | Trang chủ |
| `getHealth()` | `GET /health` | Liveness |
| `getReady()` | `GET /ready` | Readiness |
| `getTreeV1()` | `GET /api/v1/` | Toàn bộ cây v1 |
| `getProvinceChildrenV1(code)` | `GET /api/v1/p/{code}` | Huyện thuộc tỉnh v1 |
| `getDistrictChildrenV1(code)` | `GET /api/v1/d/{code}` | Xã thuộc huyện v1 |
| `getDistrictPathV1(code)` | `GET /api/v1/d/{code}/path` | Chuỗi cha cấp huyện v1 |
| `getWardPathV1(code)` | `GET /api/v1/w/{code}/path` | Chuỗi cha cấp xã v1 |
| `getTreeV2()` | `GET /api/v2/` | Toàn bộ cây v2 |
| `getProvinceChildrenV2(code)` | `GET /api/v2/p/{code}` | Xã thuộc tỉnh v2 |
| `getWardPathV2(code)` | `GET /api/v2/w/{code}/path` | Chuỗi cha cấp xã v2 |
| `convertOldToNew(body)` | `POST /api/cv/old-to-new` | Chuyển v1 → v2 |
| `convertNewToOld(body)` | `POST /api/cv/new-to-old` | Chuyển v2 → v1 |

Tất cả endpoint v1/v2 nhận tùy chọn `local?: 'vn' | 'en'` (mặc định `vn`).

## Môi trường được hỗ trợ

- Node.js ≥ 18 (Fetch API nguyên văn)
- Bun ≥ 1.0
- Trình duyệt hiện đại (Fetch API)

## Phát triển

```sh
npm install
npm run build        # TypeScript compile
npm run lint         # ESLint
npm run format       # Prettier
npm run test         # Vitest
```

## Giấy phép

MIT. Xem [LICENSE](LICENSE).

## Liên hệ

- Repository: https://github.com/NhatHaoDev3324/vietgeo_api
- SDK thu tại: `sdk/js/`
- OpenAPI: `openapi/vietgeo.openapi.yaml`
