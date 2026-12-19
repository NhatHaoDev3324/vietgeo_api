# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
