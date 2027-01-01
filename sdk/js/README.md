<p align="center">
  <img src="https://pub-ebc14eea0f6748999d4ff569cb1eef51.r2.dev/img/4cOLJDRk78twh2D7XY308iDRuL57jpTSSkPe1kUWWQ02Xvgaf6kH38va0rGm.png" alt="VietGeo" width="640">
</p>

<p align="center"><strong>Vietnamese Geography, Simplified.</strong></p>

<p align="center">
  <a href="https://www.npmjs.com/package/vietgeo"><img src="https://img.shields.io/npm/v/vietgeo" alt="npm version"></a>
  <a href="https://github.com/NhatHaoDev3324/vietgeo_api/blob/main/sdk/js/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>

[English](./README.md) | [Tiếng Việt](./README.vi.md)

## Features

- **Two administrative catalogs:** `VietGeoV1` covers the province → district → commune-level structure before July 1, 2025; `VietGeoV2` covers the province → commune-level structure from that date.
- **Localized lookups:** Browse the administrative hierarchy or look up a unit's parent chain in Vietnamese (`vn`, the default) or English (`en`).
- **Bidirectional address conversion:** Convert between V1 and V2 using administrative codes. A conversion can return multiple destinations.
- **Offline by design:** Data ships with the package. All methods are synchronous and need no network connection, API key, or client setup.

## Installation

Choose your package manager:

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

## Quick Start

Look up a ward and its province in V2, then convert a V1 address to V2:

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

Keep administrative codes as strings to preserve leading zeros.

## Documentation

See the [Developer Documentation](https://vietgeo.vn/docs) for the SDK API reference and integration guides.

## Requirements

- **Node.js 18+**, **Bun 1.0+**, or a browser app with an ESM-compatible bundler.
- Use ES module `import`. In Node.js, use `.mjs` or set `"type": "module"` in your `package.json`. CommonJS `require()` is not supported.
- TypeScript declarations are included.

## Contributing

Report bugs in [GitHub Issues](https://github.com/NhatHaoDev3324/vietgeo_api/issues) with a minimal reproduction. To submit a fix, run `bun run sdk:js:check` from the repository root and open a pull request against `main`.

## License

The SDK code is [MIT licensed](https://github.com/NhatHaoDev3324/vietgeo_api/blob/main/sdk/js/LICENSE). The bundled V2 data is licensed under CC BY 4.0; see the [data sources and attribution](https://github.com/NhatHaoDev3324/vietgeo_api#data-license).
