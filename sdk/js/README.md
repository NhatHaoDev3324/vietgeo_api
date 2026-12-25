# vietgeo — VietGeo Public API SDK for JavaScript & TypeScript

[![npm version](https://img.shields.io/npm/v/vietgeo.svg)](https://www.npmjs.com/package/vietgeo)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![TypeScript](https://img.shields.io/badge/TypeScript-Strict-blue)](https://www.typescriptlang.org/)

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

npm, Yarn, pnpm, and Bun share the same package on the npm registry.

## Quick start

```ts
import { VietGeoV1, VietGeoV2 } from 'vietgeo';

// v1: 3 levels (province → district → ward), before 01/07/2025
const v1 = new VietGeoV1();
const tree = await v1.tree();           // GET /api/v1/
const districts = await v1.children('01'); // GET /api/v1/p/01 → districts
const path = await v1.wardPath('00016');   // GET /api/v1/w/00016/path

// v2: 2 levels (province → ward), from 01/07/2025
const v2 = new VietGeoV2();
const tree = await v2.tree('en');           // GET /api/v2/ (English)
const wards = await v2.children('01');      // GET /api/v2/p/01 → wards
const path2 = await v2.wardPath('00016');   // GET /api/v2/w/00016/path

// Address conversion (requires VietGeoClient)
import { VietGeoClient } from 'vietgeo';
const client = new VietGeoClient();
const targets = await client.convertOldToNew({
  province_code: '01',
  ward_code: '00016',
});
const targets2 = await client.convertNewToOld({
  province_code: '01',
  ward_code: '00004',
});
```

## Client options

```ts
const client = new VietGeoClient({
  baseURL: 'http://127.0.0.1:3000', // local development
  timeoutMs: 5000,
});
```

## Client structure

| Class | Description |
|-------|-------------|
| `VietGeoV1` | API version v1 (province → district → ward) |
| `VietGeoV2` | API version v2 (province → ward) |
| `VietGeoClient` | Shared endpoints (`/`, `/health`, `/ready`) + address conversion |

### VietGeoV1 / VietGeoV2

| Method | V1 endpoint | V2 endpoint |
|--------|-------------|-------------|
| `tree(local?)` | `GET /api/v1/` | `GET /api/v2/` |
| `children(code, local?)` | `GET /api/v1/p/{code}` → districts | `GET /api/v2/p/{code}` → wards |
| `districtPath(code, local?)` | `GET /api/v1/d/{code}/path` | — |
| `wardPath(code, local?)` | `GET /api/v1/w/{code}/path` | `GET /api/v2/w/{code}/path` |

### VietGeoClient

| Method | Endpoint | Description |
|--------|----------|-------------|
| `home()` | `GET /` | Home page |
| `health()` | `GET /health` | Liveness check |
| `ready()` | `GET /ready` | Readiness check |
| `convertOldToNew(body, local?)` | `POST /api/cv/old-to-new` | Convert v1 → v2 |
| `convertNewToOld(body, local?)` | `POST /api/cv/new-to-old` | Convert v2 → v1 |

## Error handling

All API errors are thrown as `VietGeoError` or its subclasses:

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
    // Network error / timeout
  } else if (isVietGeoError(error)) {
    console.log(error.status);   // HTTP status
    console.log(error.code);     // Backend business code (VALIDATION_ERROR, NOT_FOUND, ...)
    console.log(error.errors);   // Validation details, if any
  }
}
```

## Types

All types are exported from the package:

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
