# vietgeo — VietGeo Public API SDK for JavaScript & TypeScript

[![npm version](https://img.shields.io/npm/v/vietgeo.svg)](https://www.npmjs.com/package/vietgeo)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![TypeScript](https://img.shields.io/badge/TypeScript-Strict-blue.svg)](https://www.typescriptlang.org/)

Client library for the [VietGeo Public API](https://github.com/NhatHaoDev3324/vietgeo_api) — a read-only REST API for Vietnamese administrative unit directories (v1 before 01/07/2025, v2 from 01/07/2025) and address conversion between the two models.

## Installation

```sh
npm install vietgeo
# or
yarn add vietgeo
# or
pnpm add vietgeo
# or
bun add vietgeo
```

## Quick start

```ts
import { VietGeoV1, VietGeoV2 } from "vietgeo";

const v1 = new VietGeoV1();
const v2 = new VietGeoV2();
```

Không có tuỳ chọn khởi tạo: client dùng cố định `https://api.vietgeo.vn`, timeout 10 giây.

## V1 API — Province → District → Ward (before 01/07/2025)

| Method | Endpoint | Returns |
|---|---|---|
| `tree(local?)` | `GET /api/v1/` | `ProvinceBranchV1[]` |
| `getProvince(local?)` | `GET /api/v1/` | `ProvinceBranchV1[]` (alias of `tree`) |
| `getDistrict(code, local?)` | `GET /api/v1/p/{code}` | `DistrictBranchV1[]` |
| `getWard(code, local?)` | `GET /api/v1/w/{code}/path` | `AddressPathV1[]` |
| `getDistrictPath(code, local?)` | `GET /api/v1/d/{code}/path` | `DistrictPathV1[]` |
| `getWardPath(code, local?)` | `GET /api/v1/w/{code}/path` | `AddressPathV1[]` |
| `convertV1ToV2(body, local?)` | `POST /api/cv/old-to-new` | `ConversionAddress[]` |

```ts
const tree = await v1.tree("vn");
const districts = await v1.getDistrict("01");
const wardPath = await v1.getWard("00016");
const districtPath = await v1.getDistrictPath("001");
const targets = await v1.convertV1ToV2({
  province_code: "01",
  district_code: "001",
  ward_code: "00016",
});
```

## V2 API — Province → Ward (from 01/07/2025)

| Method | Endpoint | Returns |
|---|---|---|
| `tree(local?)` | `GET /api/v2/` | `ProvinceBranchV2[]` |
| `getProvince(local?)` | `GET /api/v2/` | `ProvinceBranchV2[]` (alias of `tree`) |
| `getWard(code, local?)` | `GET /api/v2/p/{code}` | `WardUnit[]` |
| `getWardPath(code, local?)` | `GET /api/v2/w/{code}/path` | `AddressPathV2[]` |
| `convertV2ToV1(body, local?)` | `POST /api/cv/new-to-old` | `ConversionAddress[]` |

```ts
const tree = await v2.tree("en");
const wards = await v2.getWard("79");
const path = await v2.getWardPath("26734");
const back = await v2.convertV2ToV1({
  province_code: "01",
  ward_code: "26734",
});
```

`local` is `"vn"` or `"en"`; omit it to use the API default (`vn`).

## Error handling

All API errors are thrown as `VietGeoError` or its subclasses:

```ts
import {
  VietGeoError,
  VietGeoValidationError,
  VietGeoNotFoundError,
  VietGeoNetworkError,
  isVietGeoError,
} from "vietgeo";

try {
  await v1.getDistrict("01");
} catch (error) {
  if (error instanceof VietGeoNetworkError) {
    // Network error / timeout
  } else if (isVietGeoError(error)) {
    console.log(error.status); // HTTP status
    console.log(error.code);   // Backend business code
    console.log(error.errors); // Validation details, if any
  }
}
```

| Class | When thrown |
|---|---|
| `VietGeoNetworkError` | Network failure / timeout |
| `VietGeoValidationError` | HTTP 400 — invalid input |
| `VietGeoNotFoundError` | HTTP 404 — resource not found |
| `VietGeoRateLimitedError` | HTTP 429 — too many requests |
| `VietGeoServerBusyError` | HTTP 503 — server busy |
| `VietGeoDatasetUnavailableError` | HTTP 503 — directory not loaded |

## Types

```ts
import type {
  ProvinceUnit, DistrictUnit, WardUnit,
  ProvinceBranchV1, ProvinceBranchV2,
  DistrictBranchV1, DistrictPathV1,
  AddressPathV1, AddressPathV2,
  ConversionAddress,
  OldAddressRequest, NewAddressRequest,
  Locale,
  ProvinceCode, DistrictCode, WardCode,
  ConversionStatus,
} from "vietgeo";
```

## Supported environments

- Node.js ≥ 18 (native Fetch API)
- Bun ≥ 1.0
- Modern browsers (Fetch API)

## Development

```sh
npm install
npm run build        # TypeScript compile
npm run lint         # ESLint
npm run format       # Prettier
npm run test         # Vitest
```

## License

MIT. See [LICENSE](LICENSE).

## Contact

- Repository: https://github.com/NhatHaoDev3324/vietgeo_api
- SDK located at: `sdk/js/`
- OpenAPI: `openapi/vietgeo.openapi.yaml`
- API docs: `docs/api/v1.md`, `docs/api/v2.md`, `docs/api/conversion.md`
