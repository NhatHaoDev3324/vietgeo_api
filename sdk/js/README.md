# VietGeo for JavaScript and TypeScript

Look up Vietnamese administrative units and convert addresses offline. The package includes two catalogs:

- `VietGeoV1`: before July 1, 2025 (province → district → ward).
- `VietGeoV2`: from July 1, 2025 (province → ward).

All calls are synchronous. No API key, network connection at runtime, or client setup is required.

## Install

```sh
npm install vietgeo
# or: bun add vietgeo
```

Use ESM `import` in Node.js 18+, Bun 1+, or a browser app with a bundler. For Node.js, use an `.mjs` file or set `"type": "module"` in your `package.json`. CommonJS `require()` is not supported. TypeScript declarations are included.

## Quick start

```js
import { VietGeoV1, VietGeoV2 } from "vietgeo";

const districts = VietGeoV1.getDistrict("01"); // Districts in Hanoi (V1)
const wards = VietGeoV2.getWard("01", "en"); // Wards in Hanoi (V2), in English
const { province, ward } = VietGeoV2.getWardPath("00004");

console.log(districts[0].full_name, wards[0].full_name);
console.log(ward.full_name, province.full_name);
```

Keep codes as strings to preserve leading zeroes: province `"01"`, district `"001"`, ward `"00004"`. The optional `locale` is `"vn"` (Vietnamese, the default) or `"en"` (English).

## API reference

### `VietGeoV1`

| Method | Returns |
| --- | --- |
| `tree(locale?)` | Provinces with nested `districts` and `wards` |
| `getProvince(locale?)` | Flat list of provinces |
| `getDistrict(province, locale?)` | Districts under a province code or slug |
| `getWard(district, locale?)` | Wards under a district code or slug |
| `getDistrictPath(code, locale?)` | `{ province, district }` |
| `getWardPath(code, locale?)` | `{ province, district, ward }` |
| `convertV1ToV2(address, locale?)` | `ConversionResult` |

### `VietGeoV2`

| Method | Returns |
| --- | --- |
| `tree(locale?)` | Provinces with nested `wards` |
| `getProvince(locale?)` | Flat list of provinces |
| `getWard(province, locale?)` | Wards under a province code or slug |
| `getWardPath(code, locale?)` | `{ province, ward }` |
| `convertV2ToV1(address, locale?)` | `ConversionResult` |

Path methods accept codes only. For child lists, slugs use the selected locale. If a slug matches multiple parents, their children are combined and sorted by code; use a code to select one parent. An existing parent with no children returns `[]`.

Each unit has `code`, `name`, `full_name`, `type`, and `slug`. `type` is a localized display label, such as `"Phường"` or `"Ward"`, not a machine key.

## Convert an address

```js
import { VietGeoV1, VietGeoV2 } from "vietgeo";

const forward = VietGeoV1.convertV1ToV2({
  province_code: "01",
  ward_code: "00016",
});

const reverse = VietGeoV2.convertV2ToV1({
  province_code: "01",
  ward_code: "00004",
});

console.log(forward.status, forward.targets); // Can contain more than one address
console.log(reverse.status, reverse.targets);
```

V1 → V2 requires `province_code`; `district_code` and `ward_code` are optional. V2 → V1 requires both `province_code` and `ward_code`. Supply codes from the source catalog. Each target contains a `province` and, when applicable, a `district` or `ward` (or both).

| `status` | Meaning |
| --- | --- |
| `mapped` | The bundled data contains a complete mapping. |
| `no_mapping` | No mapping is available; `targets` is empty. |
| `incomplete` | The mapping is partial; `targets` contains only known destinations. |

Do not assume a conversion has exactly one target. The SDK does not infer missing mappings from names or boundaries.

## Handle errors

Invalid input throws an `Error` with `code: "VALIDATION_ERROR"` and a `field` (for example, if a ward and province do not belong together). Unknown codes or slugs throw an `Error` with `code: "NOT_FOUND"`. A valid address with no conversion is a `no_mapping` result, not an exception.

## Data and license

The catalog snapshot is bundled with each release. Upgrade `vietgeo` to get a newer snapshot; the SDK never downloads updates at runtime.

The SDK is MIT-licensed. See the [data sources and terms](https://github.com/NhatHaoDev3324/vietgeo_api#data-license) for the bundled data.
