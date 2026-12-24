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

// v1: 3 cấp (tỉnh → huyện → xã), trước 01/07/2025
const v1 = await client.v1.tree();           // GET /api/v1/
const districts = await client.v1.children('01'); // GET /api/v1/p/01 → huyện
const path = await client.v1.wardPath('00016');   // GET /api/v1/w/00016/path

// v2: 2 cấp (tỉnh → xã), từ 01/07/2025
const v2 = await client.v2.tree();           // GET /api/v2/
const wards = await client.v2.children('01');  // GET /api/v2/p/01 → xã
const path2 = await client.v2.wardPath('00016'); // GET /api/v2/w/00016/path

// Tùy chọn local: 'vn' (mặc định) hoặc 'en'
await client.v1.tree('en');
await client.v2.tree('en');

// Chuyển địa chỉ (cross-version)
const targets = await client.convertOldToNew({
  province_code: '01',
  ward_code: '00016',
});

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

## Cấu trúc client

| Thuộc tính | Kiểu | Mô tả |
|------------|------|-------|
| `client.v1` | `VietGeoV1Client` | API phiên bản v1 (tỉnh → huyện → xã) |
| `client.v2` | `VietGeoV2Client` | API phiên bản v2 (tỉnh → xã) |
| `client.home()` | `() => Promise<HomeResponse>` | `GET /` |
| `client.health()` | `() => Promise<HealthResponse>` | `GET /health` |
| `client.ready()` | `() => Promise<ReadyResponse>` | `GET /ready` |
| `client.convertOldToNew(body, local?)` | `(OldAddressRequest, 'vn'\|'en'?) => Promise<ConversionAddress[]>` | `POST /api/cv/old-to-new` |
| `client.convertNewToOld(body, local?)` | `(NewAddressRequest, 'vn'\|'en'?) => Promise<ConversionAddress[]>` | `POST /api/cv/new-to-old` |

### VietGeoV1Client / VietGeoV2Client

| Method | v1 endpoint | v2 endpoint |
|--------|-------------|-------------|
| `tree(local?)` | `GET /api/v1/` | `GET /api/v2/` |
| `children(code, local?)` | `GET /api/v1/p/{code}` → huyện | `GET /api/v2/p/{code}` → xã |
| `districtPath(code, local?)` | `GET /api/v1/d/{code}/path` | — |
| `wardPath(code, local?)` | `GET /api/v1/w/{code}/path` | `GET /api/v2/w/{code}/path` |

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
  const v1 = await client.v1.tree();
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
