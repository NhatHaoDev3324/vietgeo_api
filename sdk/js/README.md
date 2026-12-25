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

### 1. Import

```ts
import {
  VietGeo,
  VietGeoV1,
  VietGeoV2,
  VietGeoClient,
} from 'vietgeo';
```

### 2. Create a client

| Class | When to use |
|-------|-------------|
| `new VietGeo('v1')` | V1 API (province → district → ward, before 01/07/2025) |
| `new VietGeo('v2')` | V2 API (province → ward, from 01/07/2025) |
| `new VietGeoV1()` | V1 only, shorthand |
| `new VietGeoV2()` | V2 only, shorthand |
| `new VietGeoClient()` | Shared endpoints (`/`, `/health`, `/ready`) + address conversion |

```ts
// Default: connects to https://api.vietgeo.vn, language Vietnamese
const v1 = new VietGeo('v1');
const v2 = new VietGeo('v2');

// Or with options
const client = new VietGeo({
  version: 'v1',
  baseURL: 'http://127.0.0.1:3000', // local development
  timeoutMs: 5000,
  local: 'vn',        // 'vn' or 'en'
  cache: true,        // in-memory cache
  cacheTTLSeconds: 300,
});

// Shorthand classes (same as new VietGeo('v1') / new VietGeo('v2'))
const v1 = new VietGeoV1();
const v2 = new VietGeoV2();
```

---

## V1 API — Province → District → Ward (before 01/07/2025)

### Get full tree

```ts
const v1 = new VietGeoV1();

const tree = await v1.provinces();        // GET /api/v1/
// tree = { version: 'v1', data: ProvinceBranchV1[] }
```

### Get districts under a province

```ts
const districts = await v1.children('01'); // GET /api/v1/p/01
// districts = { version: 'v1', data: DistrictBranchV1[] }
```

### Get ward ancestor path

```ts
const path = await v1.path('00016');       // GET /api/v1/w/00016/path
// path = AddressPathV1[]
```

### Get district ancestor path (V1 only)

```ts
const districtPath = await v1.districtPath('001'); // GET /api/v1/d/001/path
```

### Search units

```ts
const results = await v1.search('Ba Đình'); // searches code, name, full_name, slug
```

### Get unit by code

```ts
const unit = await v1.getUnit('00016'); // UnitMatch | null
```

---

## V2 API — Province → Ward (from 01/07/2025)

### Get full tree

```ts
const v2 = new VietGeoV2();

const tree = await v2.provinces('en');   // GET /api/v2/?local=en
// tree = { version: 'v2', data: ProvinceBranchV2[] }
```

### Get wards under a province

```ts
const wards = await v2.children('01');   // GET /api/v2/p/01
// wards = { version: 'v2', data: WardUnit[] }
```

### Get ward ancestor path

```ts
const path = await v2.path('00016');     // GET /api/v2/w/00016/path
```

> V2 does **not** have `districtPath()` — use `path()` for ward paths instead.

---

## Shared endpoints + address conversion

### VietGeoClient

```ts
import { VietGeoClient } from 'vietgeo';

const client = new VietGeoClient();

// GET / — home
const home = await client.home();          // { data: 'VietGeo Api' }

// GET /health — liveness
const health = await client.health();      // HealthResponse

// GET /ready — readiness (both directories loaded)
const ready = await client.ready();        // ReadyResponse

// POST /api/cv/old-to-new — convert v1 address → v2
const targets = await client.convertOldToNew(
  { province_code: '01', ward_code: '00016' },
  'vn'
);

// POST /api/cv/new-to-old — convert v2 address → v1
const targets2 = await client.convertNewToOld(
  { province_code: '01', ward_code: '00004' },
  'vn'
);

// Access v1 / v2 clients directly
const v1Tree = await client.v1.provinces();
const v2Tree = await client.v2.provinces();
```

### Convert via VietGeo class

```ts
const v1 = new VietGeo('v1');

const converted = await v1.convert(
  { province_code: '01', ward_code: '00016' },
  { from: 'v1', to: 'v2' },
  'vn'
);
// POST /api/cv/old-to-new

const convertedBack = await v1.convert(
  { province_code: '01', ward_code: '00004' },
  { from: 'v2', to: 'v1' },
  'vn'
);
// POST /api/cv/new-to-old
```

---

## Error handling

All API errors are thrown as `VietGeoError` or its subclasses:

```ts
import {
  VietGeoError,
  VietGeoValidationError,
  VietGeoNotFoundError,
  VietGeoRateLimitedError,
  VietGeoServerBusyError,
  VietGeoDatasetUnavailableError,
  VietGeoNetworkError,
  isVietGeoError,
} from 'vietgeo';

try {
  const tree = await v1.provinces();
} catch (error) {
  if (error instanceof VietGeoNetworkError) {
    // Network error / timeout
    console.log(error.message);
  } else if (isVietGeoError(error)) {
    console.log(error.status);   // HTTP status (400, 404, 429, 503, ...)
    console.log(error.code);     // Backend business code
    console.log(error.errors);   // Validation details, if any
  }
}
```

### Error classes

| Class | When thrown |
|-------|-------------|
| `VietGeoNetworkError` | Network failure / timeout |
| `VietGeoValidationError` | HTTP 400 — invalid input |
| `VietGeoNotFoundError` | HTTP 404 — resource not found |
| `VietGeoRateLimitedError` | HTTP 429 — too many requests |
| `VietGeoServerBusyError` | HTTP 503 — server busy |
| `VietGeoDatasetUnavailableError` | HTTP 503 — directory not loaded |

---

## Types

All types are exported from the package:

```ts
import type {
  ProvinceUnit, DistrictUnit, WardUnit,
  ProvinceBranchV1, ProvinceBranchV2,
  AddressPathV1, AddressPathV2,
  DistrictPathV1,
  ConversionAddress,
  OldAddressRequest, NewAddressRequest,
  Locale,   // 'vn' | 'en'
  ProvinceCode, DistrictCode, WardCode,
  ConversionStatus,
  VietGeoConfig,
  VietGeoClientOptions,
} from 'vietgeo';
```

### Common type shapes

```ts
interface UnitFields {
  code: string;        // e.g. '01', '001', '00016'
  name: string;        // e.g. 'Hà Nội', 'Ba Đình'
  full_name: string;   // e.g. 'Thành phố Hà Nội', 'Phường Ba Đình'
  type: string;        // localized label, e.g. 'Phường', 'Quận', 'Tỉnh'
  slug: string;        // e.g. 'ha-noi', 'ba-dinh'
}

interface ProvinceBranchV1 extends UnitFields {
  districts: DistrictBranchV1[];  // each with wards: WardUnit[]
}

interface ProvinceBranchV2 extends UnitFields {
  wards: WardUnit[];              // flat wards under province
}

interface AddressPathV1 {
  province: UnitFields;
  district: UnitFields;
  ward?: UnitFields;
}

interface AddressPathV2 {
  province: UnitFields;
  ward: UnitFields;
}
```

---

## Supported environments

- Node.js ≥ 18 (native Fetch API)
- Bun ≥ 1.0
- Modern browsers (Fetch API)

---

## Development

```sh
npm install
npm run build        # TypeScript compile
npm run lint         # ESLint
npm run format       # Prettier
npm run test         # Vitest
```

---

## License

MIT. See [LICENSE](LICENSE).

## Contact

- Repository: https://github.com/NhatHaoDev3324/vietgeo_api
- SDK located at: `sdk/js/`
- OpenAPI: `openapi/vietgeo.openapi.yaml`
- API docs: `docs/api/v1.md`, `docs/api/v2.md`, `docs/api/conversion.md`
