# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.5.0](https://github.com/NhatHaoDev3324/vietgeo_api/compare/v0.4.0...v0.5.0) - 2026-12-25

### Added

- *(sdk)* commit remaining VietGo redesign files
- *(sdk)* redesign VietGeo client with ProvinceTree and children
- *(sdk)* add getProvince/getDistrict/getWard/getDistrictPath/getWardPath convenience methods
- *(sdk)* add JavaScript/TypeScript SDK, Rust SDK, Public OpenAPI, and CI workflows
- *(db)* add catalog slug lookup indexes

### Fixed

- *(js-sdk)* cache test compatibility with Node.js 20
- *(ci)* remove npm cache since no lock file exists
- *(ci)* use npm install and remove missing package-lock.json cache path
- *(ci)* correct cargo fmt manifest-path position
- *(ci)* use actions/setup-node@v4 tag instead of invalid SHA

### Other

- *(js-sdk)* apply prettier formatting to index and VietGeo
- *(js-sdk)* apply prettier formatting
- *(sdk)* split into VietGeoV1, VietGeoV2, VietGeoClient classes
- *(sdk)* rename methods to v1/v2 namespace with shorter names
- ignore sdk/rust/target build artifacts
- add 2026-12-24 audit report
- *(catalog)* restrict endpoints to the documented contract
- *(catalog)* precompress gzip and make response cache LRU
- *(scripts)* add cargo clean command
- *(release)* group release branches by version

## [0.4.0](https://github.com/NhatHaoDev3324/vietgeo_api/compare/v0.3.2...v0.4.0) - 2026-12-19

### Added

- *(catalog)* add address path APIs and generation snapshot cache
- *(convert)* add gateway address conversion endpoints /api/cv/*
- *(catalog)* localize v1 and v2 for v0.4.0

### Fixed

- *(ci)* run acceptance PostgreSQL on loopback

### Other

- *(deploy)* run deployment when publish succeeds
- *(scripts)* streamline local development commands
- clean up source and remove duplicate Postman collection
- *(release)* automate VietGeo releases with release-plz
- reorganize API modules and unify catalog migrations
- *(catalog)* speed up snapshots and compress responses
