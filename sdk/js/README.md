# vietgeo — VietGeo API SDK for JavaScript & TypeScript

Official client for the [VietGeo Public API](https://github.com/NhatHaoDev3324/vietgeo_api) — a read-only REST API for Vietnamese administrative units (v1 before 01/07/2025, v2 from 01/07/2025) and address conversion between the two versions.

**Easy:** install and call, no configuration, no API key.  
**Fast:** talks directly to the REST API over native Fetch — no hidden cache, no state, no overhead.  
**Simple:** one method maps to exactly one endpoint; responses are fully typed in TypeScript.

## Installation

```sh
npm install vietgeo
# or
bun add vietgeo
# or
pnpm add vietgeo
# or
yarn add vietgeo
```

No runtime dependencies. Works on Node.js ≥ 18, Bun ≥ 1.0, and modern browsers (native Fetch API). Published as an ESM package.

## Quick start

```ts
import { VietGeoV1, VietGeoV2 } from "vietgeo";

// No options, no configuration
const v1 = new VietGeoV1();
const v2 = new VietGeoV2();

// Fetch the full administrative tree
const treeV1 = await v1.tree(); // v1: province → district → ward
const treeV2 = await v2.tree(); // v2: province → ward
```

The client always uses `https://api.vietgeo.vn` with a 10-second timeout.

## Choose an API version

| Class | Structure | Use for |
|---|---|---|
| `VietGeoV1` | 3 levels: province → district → ward | Data before 01/07/2025 |
| `VietGeoV2` | 2 levels: province → ward | Data from 01/07/2025 |

Every method accepts an optional final `local?: "vn" | "en"`. Omit it to use the API default (`vn`).

## VietGeoV1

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
const v1 = new VietGeoV1();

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

`convertV1ToV2` requires all of `province_code`, `district_code`, and `ward_code`.

## VietGeoV2

| Method | Endpoint | Returns |
|---|---|---|
| `tree(local?)` | `GET /api/v2/` | `ProvinceBranchV2[]` |
| `getProvince(local?)` | `GET /api/v2/` | `ProvinceBranchV2[]` (alias of `tree`) |
| `getWard(code, local?)` | `GET /api/v2/p/{code}` | `WardUnit[]` |
| `getWardPath(code, local?)` | `GET /api/v2/w/{code}/path` | `AddressPathV2[]` |
| `convertV2ToV1(body, local?)` | `POST /api/cv/new-to-old` | `ConversionAddress[]` |

```ts
const v2 = new VietGeoV2();

const tree = await v2.tree("en");
const wards = await v2.getWard("79");
const path = await v2.getWardPath("26734");

const back = await v2.convertV2ToV1({
  province_code: "01",
  ward_code: "26734",
});
```

## Main types

```ts
interface UnitFields {
  code: string;
  name: string;
  full_name: string;
  type: string; // localized label, e.g. "Phường", "Quận", "Tỉnh"
  slug: string;
}

interface ProvinceBranchV1 extends UnitFields {
  districts: DistrictBranchV1[]; // each district has wards: WardUnit[]
}

interface ProvinceBranchV2 extends UnitFields {
  wards: WardUnit[];
}

interface AddressPathV1 {
  province: ProvinceUnit;
  district: DistrictUnit;
  ward?: WardUnit;
}

interface DistrictPathV1 {
  province: ProvinceUnit;
  district: DistrictUnit;
}

interface AddressPathV2 {
  province: ProvinceUnit;
  ward: WardUnit;
}

interface ConversionAddress {
  province: ProvinceUnit;
  district?: DistrictUnit;
  ward?: WardUnit;
}
```

All types are exported from `vietgeo`, for example:

```ts
import type {
  ProvinceBranchV1,
  ProvinceBranchV2,
  AddressPathV1,
  AddressPathV2,
  DistrictPathV1,
  ConversionAddress,
  OldAddressRequest,
  NewAddressRequest,
  Locale,
  UnitFields,
  ProvinceUnit,
  DistrictUnit,
  WardUnit,
} from "vietgeo";
```

## Error handling

All API errors are normalized to `VietGeoError` (or a subclass):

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
    // Network failure or timeout
  } else if (isVietGeoError(error)) {
    console.log(error.status); // HTTP status
    console.log(error.code);   // backend business code
    console.log(error.errors); // validation details, if any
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
| `VietGeoDatasetUnavailableError` | HTTP 503 — dataset not loaded |
| `VietGeoNotSupportedError` | Method not supported by the current version |

`VietGeoError` carries `status`, `code`, `message`, `errors`, `body`, and `url`.

## Development

```sh
npm install
npx tsc --noEmit      # TypeScript check
npx prettier --check src tests
npx vitest run        # run tests
npm run build         # build package
```

Source layout: `src/client.ts` (v1/v2 clients), `src/convert.ts` (conversion request normalization), `src/errors.ts`, `src/types.ts`, `src/index.ts`.

- Repository: https://github.com/NhatHaoDev3324/vietgeo_api
- SDK location: `sdk/js/`
- OpenAPI: `openapi/vietgeo.openapi.yaml`
- API docs: `docs/api/v1.md`, `docs/api/v2.md`, `docs/api/conversion.md`

## License

MIT. See [LICENSE](LICENSE).
