# AGENTS.md

VietGeo API: REST API **chỉ đọc** danh mục đơn vị hành chính Việt Nam (v1 trước 01/07/2025, v2 từ 01/07/2025). Rust 2024 + Axum + SQLx + PostgreSQL.

Nguồn sự thật: `README.md` (vận hành, deploy, nạp dữ liệu), `docs/api/{v1,v2,conversion}.md` + `docs/api/openapi.yaml` (hợp đồng), `docs/architecture/api.md` (kiến trúc, schema, cache). Đọc các file này trước khi sửa hành vi API.

## Ngôn ngữ

- Tài liệu, comment, output CLI: **tiếng Việt**. Identifier, tên bảng/cột, commit message: tiếng Anh, Conventional Commits (`feat(convert): ...`).
- Message lỗi trả client nằm ở `src/response/business_code.rs` và là tiếng Anh; sửa ở đó, không hard-code trong handler.

## Lệnh

| Việc | Lệnh |
|---|---|
| Verify khớp CI | `cargo fmt --all -- --check` → `cargo clippy --locked --all-targets --all-features -- -D warnings` → `cargo test --locked --all-features` → `cargo build --locked --release` |
| Chạy API | `bun run dev` hoặc `cargo run --locked --bin vietgeo_api` |
| Migration và seed | `bun run migrate` hoặc `cargo run --locked --bin migrate_database -- migrations` |
| Thay v1+v2 bằng JSON bên ngoài | `cargo run --locked --bin catalog_data -- import-all <dir>` (sau migrations) |
| Xuất JSON | `bun run dataset:export <thư-mục-mới>` |
| Check nhanh | `bun check` (dùng `--target-dir target/check`) |
| Benchmark HTTP release | `bun scripts/bench.js http://127.0.0.1:3000` (30 giây hoặc 10.000 request/case; `BENCH_*`) |

- CI chạy clippy với `-D warnings` trên Rust **1.100** — README chỉ ghi `cargo clippy`, đừng bỏ `-D warnings`.
- `bun check` dùng target dir riêng để tránh lock file trên Windows khi `dev`/`test` đang chạy. Nếu linker không ghi được `target`: `$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'VietGeo\cargo-target'`.
- `sqlx` (`=0.8.6`) và `utoipa-swagger-ui` (`=9.0.2`) pin chính xác; nâng version là thay đổi có chủ đích.

## Kiểm thử

- Unit test nằm inline `#[cfg(test)]`; `cargo test --locked` **không** chạy acceptance test.
- Acceptance test cần DB Postgres **mới, riêng**, tên đúng `vietgeo_verify`, host là IP loopback tường minh, cộng thư mục scratch tồn tại **ngoài repo**:
  `VIETGEO_TEST_DATABASE_URL` + `VIETGEO_TEST_SCRATCH`, rồi
  `cargo test --locked --test postgres_dataset -- --ignored --test-threads=1 --nocapture`.
  Test spawn binary thật và chạy migration/import lên DB đó → tuyệt đối không trỏ vào DB project.
- `tests/postgres_dataset.rs` kiểm tra lịch sử migration schema và seed, cùng các mốc nâng cấp từ 0001–0010 → **thêm migration mới phải cập nhật test này**.

## Migration và dữ liệu

- Migration đã áp dụng là bất biến (SQLx checksum): không sửa file cũ, không sửa `_sqlx_migrations`; thêm `00NN_*.sql` mới.
- API không migrate/import lúc khởi động; hai việc đó chỉ qua CLI.
- `migrations/` chứa cả schema và seed. `0015` và `0016` là dữ liệu chuẩn, chỉ khởi tạo danh mục trống; không có thư mục hoặc lệnh seed riêng. Các DB đã dùng `0015` cho schema địa chỉ hoặc đã nạp seed `0020`–`0021` không tương thích với bộ này. `catalog_data import-all` dành cho JSON bên ngoài và thay toàn bộ danh mục (mỗi phiên bản một giao dịch). `slug` do PostgreSQL sinh (`public.administrative_unit_slug`) và importer từ chối slug sai.
- `migrations/0014_seed_administrative_conversions.sql` sinh từ `scripts/build-conversion-migration.py` (workbook pin SHA-256) — không sửa tay.
- Không thêm endpoint ghi/sửa/xóa danh mục; dữ liệu chỉ vào qua migration hoặc importer.

## Hợp đồng API

- v1/v2 trả **mảng JSON trần** khi thành công: không envelope, không phân trang. Lỗi dùng envelope trong `src/response/`.
- Tra theo mã: trả mảng đúng 1 phần tử; mã sai định dạng → 400/422, mã đúng định dạng nhưng không tồn tại → 404; `parent_code` không tồn tại → `[]` (không phải 404).
- `?local=vn|en` (mặc định `vn`). `type` trong response là **nhãn đã bản địa hóa** (vd `Phường`), nhưng filter `?type=` và dataset dùng key kỹ thuật (`ward`). Đừng "đồng bộ" hai thứ này.
- `docs/api/openapi.yaml` viết tay, nhúng lúc compile bằng `include_str!` trong `src/modules/documentation/handler.rs` → sửa endpoint phải sửa YAML rồi build lại; `bun run postman:sync` đọc chính file này.
- Thêm route: đăng ký trong `router.rs` của module, ghép ở `src/modules/router.rs`. Layout: `handler.rs` (HTTP) / `service.rs` (nghiệp vụ) / `repository.rs` (SQL) / `dto.rs` (dữ liệu trao đổi) / `model.rs` (kiểu nội bộ). Danh mục chung ở `src/modules/catalog/`; phần riêng từng phiên bản ở `catalog/v1/` và `catalog/v2/`.
- SQL dùng `sqlx::query*` runtime (không có macro `query!`, không có `.sqlx`) → lỗi SQL chỉ lộ khi chạy; luôn bind tham số, không nối chuỗi từ input.

## Cấu hình

- `.env` được đọc từ **thư mục hiện tại** (`Path::new(".env")`), biến môi trường tiến trình thắng `.env`. `bunfig.toml` tắt auto-load `.env` của Bun để giữ đúng thứ tự này.
- Không còn Redis, `REDIS_*`, `ACTIVE_SNAPSHOT_TTL_MS`; snapshot danh mục nằm trong RAM (`CATALOG_CACHE_TTL_SECONDS`, `0` = tắt và đọc SQL trực tiếp). `CATALOG_REFRESH_INTERVAL_MS` mặc định 1000 gom generation check; `0` kiểm tra mỗi request.
- Trong container, `DATABASE_URL` do `deploy/docker-entrypoint.sh` dựng từ `DB_*` + `DB_PASSWORD_FILE`; đặt cả `DATABASE_URL` và `DB_PASSWORD_FILE` sẽ bị từ chối.

## Git, CI, deploy

- `.github/workflows/ci.yml` kiểm tra PR vào `main` và push `main` trên Rust 1.100, bao gồm acceptance test với PostgreSQL riêng. `.github/workflows/deploy.yml` chỉ build image `sha-<commit>` và deploy theo digest khi CI của commit `main` đạt.
- release-plz quản lý version phần mềm, changelog, Git tag và GitHub Release. Không tự sửa `version` trong `Cargo.toml`; xem [quy trình phát hành](README.md#phát-hành-phiên-bản-phần-mềm).
- Không commit `.env`, `.env.docker`, `secrets/`, `logs/`, `exported-catalogs/`.
- Không chạy `docker compose down -v` trên DB cần giữ; không chạy migration/import lên DB đang phục vụ khi chưa backup.

## Hệ sinh thái SDK và Public OpenAPI

- Public OpenAPI nằm tại `openapi/vietgeo.openapi.yaml` (chuẩn hóa từ `docs/api/openapi.yaml`). Là nguồn contract chính thức giữa backend và SDK.
- JavaScript/TypeScript SDK tại `sdk/js/`, phát hành với tên `vietgeo` trên npm. Có `package.json`, `tsconfig.json`, `vitest.config.ts`, source trong `src/`, tests trong `tests/`.
  - Class: `VietGeoV1`, `VietGeoV2`, `VietGeoClient`.
  - Method v1: `tree()`, `children(code)`, `districtPath(code)`, `wardPath(code)`, `getProvince(local?)`, `getDistrict(code, local?)`, `getWard(code, local?)`, `getDistrictPath(code, local?)`, `getWardPath(code, local?)`.
  - Method v2: `tree()`, `children(code)`, `wardPath(code)`, `getProvince(local?)`, `getWard(code, local?)`, `getWardPath(code, local?)`.
  - Method chung (VietGeoClient): `home()`, `health()`, `ready()`, `convertOldToNew(body, local?)`, `convertNewToOld(body, local?)`.
- Rust SDK tại `sdk/rust/`, phát hành với tên `vietgeo` trên crates.io. Có `Cargo.toml`, source trong `src/`, tests inline.
  - Class: `VietGeoV1`, `VietGeoV2`, `VietGeoClient`.
  - Method v1: `tree()`, `children()`, `district_path()`, `ward_path()`, `get_province()`, `get_district()`, `get_ward()`, `get_district_path()`, `get_ward_path()`.
  - Method v2: `tree()`, `children()`, `ward_path()`, `get_province()`, `get_ward()`, `get_ward_path()`.
  - Method chung (VietGeoClient): `home()`, `health()`, `ready()`, `convert_old_to_new()`, `convert_new_to_old()`.
- Khi thay đổi API: cập nhật `openapi/vietgeo.openapi.yaml` → build lại backend → cập nhật types trong cả 2 SDK.
- Không tạo endpoint hoặc schema không tồn tại trong backend. SDK chỉ gọi các endpoint đã có trong OpenAPI.
- Quy tắc verify cho SDK JS/TS: `npx tsc --noEmit` → `npx prettier --check src tests` → `npx vitest run` → `npm run build`.
- Quy tắc verify cho SDK Rust: `cargo fmt --all -- --check --manifest-path sdk/rust/Cargo.toml` → `cargo clippy --locked --all-targets --all-features --manifest-path sdk/rust/Cargo.toml -- -D warnings` → `cargo test --locked --all-features --manifest-path sdk/rust/Cargo.toml` → `cargo build --locked --release --manifest-path sdk/rust/Cargo.toml`.
- Không commit `node_modules/`, `package-lock.json`, `sdk/rust/target/` (xem `.gitignore`).
