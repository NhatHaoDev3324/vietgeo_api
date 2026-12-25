# PROJECT CONTEXT — VietGeo API

Tài liệu này được viết để một AI Assistant khác có thể hiểu toàn bộ dự án VietGeo API, tư vấn kiến trúc, đề xuất tính năng và viết prompt chính xác cho AI Coding Agent mà không phá vỡ định hướng hiện tại.

**Loại tài liệu:** Khảo sát, phân tích và hệ thống hóa thông tin. Không phải tài liệu thiết kế mới.  
**Trạng thái:** Chỉ đọc source code và tài liệu hiện có, không sửa code, không thay đổi database.  
**Ngôn ngữ:** Tiếng Việt; identifier, tên bảng/cột, commit message, thuật ngữ kỹ thuật giữ nguyên tiếng Anh.  
**Nguồn sự thật:** `README.md`, `AGENTS.md`, `docs/api/{v1,v2,conversion}.md`, `docs/api/openapi.yaml`, `docs/architecture/api.md`, source code trong `src/`, migration trong `migrations/`.

---

## 1. Executive Summary

VietGeo API là một REST API **chỉ đọc** danh mục đơn vị hành chính Việt Nam, xây dựng bằng Rust 2024 + Axum + SQLx + PostgreSQL. Hệ thống phục vụ hai phiên bản danh mục:

- **v1** — mô hình ba cấp (tỉnh → huyện → xã) cho dữ liệu **trước ngày 01/07/2025** (trước khi tổ chức lại địa giới hành chính).
- **v2** — mô hình hai cấp (tỉnh → xã/phường/đặc khu) cho dữ liệu **từ ngày 01/07/2025** (hiện hành).

Ngoài ra có hai endpoint chuyển đổi địa chỉ hai chiều (`/api/cv/old-to-new`, `/api/cv/new-to-old`) dùng cho API gateway, kết quả trả về mảng địa chỉ đích và trạng thái nằm ở header `X-Conversion-Status`.

API không cho phép ghi/sửa/xóa dữ liệu qua HTTP. Dữ liệu chỉ vào qua migration SQL hoặc CLI importer (`catalog_data import-all`). Cache danh mục nằm trong RAM, không dùng Redis. CI chạy trên Rust 1.100, deploy qua GitHub Actions + Docker Hub.

**Version phần mềm hiện tại:** `0.4.0` (xem `Cargo.toml`). Đây là version của phần mềm, không liên quan đến phiên bản endpoint `/api/v1/` hay `/api/v2/`.

---

## 2. Product Overview

### 2.1 Vấn đề giải quyết

Việt Nam đã tổ chức lại địa giới hành chính từ ngày 01/07/2025 (theo Nghị quyết 202/2025/QH15): nhiều huyện bị bãi, đặc khu được thành lập, cấp huyện bị loại khỏi mô hình hiện hành ở một số tỉnh. Điều này dẫn đến:

- Mã đơn vị hành chính cũ (v1) không còn khớp với danh mục hiện hành (v2).
- Cần một cách tra cứu và chuyển đổi địa chỉ giữa hai mô hình có căn cứ pháp lý.
- Cần API chỉ đọc, cao độ tin cậy, phục vụ tra cứu danh mục và chuyển đổi địa chỉ cho các hệ thống phía sau API gateway.

### 2.2 Đối tượng người dùng mục tiêu

- Các hệ thống backend cần tra cứu đơn vị hành chính Việt Nam (tỉnh/huyện/xã) theo mã hoặc slug.
- API gateway cần chuyển đổi địa chỉ từ mã v1 sang v2 và ngược lại.
- Các ứng dụng cần danh sách xã/phường/đặc khu thuộc một tỉnh hiện hành.
- Các ứng dụng cần chuỗi tổ tiên (`/path`) của một đơn vị cấp huyện hoặc xã.

### 2.3 Phạm vi chức năng

| Chức năng | Endpoint | Mô tả |
|---|---|---|
| Toàn bộ cây v1 | `GET /api/v1/` | Mảng nhánh tỉnh → huyện → xã, sắp theo mã |
| Con huyện của tỉnh v1 | `GET /api/v1/p/{code}` | Mảng cấp huyện thuộc tỉnh/thành phố `{code}` |
| Con xã của huyện v1 | `GET /api/v1/d/{code}` | Mảng cấp xã thuộc quận/huyện `{code}` |
| Chuỗi cha cấp huyện v1 | `GET /api/v1/d/{code}/path` | `[{province, district}]` |
| Chuỗi cha cấp xã v1 | `GET /api/v1/w/{code}/path` | `[{province, district, ward}]` |
| Toàn bộ cây v2 | `GET /api/v2/` | Mảng nhánh tỉnh → xã |
| Con xã của tỉnh v2 | `GET /api/v2/p/{code}` | Mảng cấp xã thuộc tỉnh/thành phố `{code}` |
| Chuỗi cha cấp xã v2 | `GET /api/v2/w/{code}/path` | `[{province, ward}]` |
| Chuyển đổi v1 → v2 | `POST /api/cv/old-to-new` | Mảng địa chỉ v2 có căn cứ, header `X-Conversion-Status` |
| Chuyển đổi v2 → v1 | `POST /api/cv/new-to-old` | Mảng địa chỉ v1 có căn cứ, header `X-Conversion-Status` |
| Trang chủ / health / ready | `GET /`, `/health`, `/ready` | Dịch vụ chung |
| OpenAPI + Swagger UI | `GET /openapi.yaml`, `/docs` | Tài liệu API |

### 2.4 Giới hạn hiện tại

- Không có phân trang; toàn bộ cây có thể lớn (~1.1 MB cho v1 tree).
- Không có endpoint chi tiết một đơn vị (đã bỏ `/api/v1/w/{code}`, `/api/v2/w/{code}`, `/api/v1/p/`, `/api/v1/d/`, `/api/v1/w/`, `/api/v2/p/`, `/api/v2/w/`, `/api/v2/d/` — trả `404`).
- Không có tìm kiếm theo tên tự do, theo đường phố, theo tọa độ.
- Không có endpoint ghi/sửa/xóa danh mục.
- Không dùng Redis; cache RAM reset khi restart.
- Chỉ phục vụ trên một instance API mỗi Compose stack (không clustering).

### 2.5 Định hướng phát triển dài hạn (kế hoạch, chưa triển khai)

Mở rộng API, cải thiện tìm kiếm/chuyển đổi địa chỉ, SDK Rust và JavaScript/TypeScript, publish package, cải thiện CI/CD. Xem phần 14 (Roadmap & Future Possibilities). Đây là đề xuất, chưa tồn tại trong code.

---

## 3. Technology Stack

| Thành phần | Công nghệ | Phiên bản | Vai trò |
|---|---|---|---|
| Ngôn ngữ | Rust | edition 2024, kiểm tra trên Rust 1.100 | Code chính, CLI |
| Web framework | Axum | 0.8.9 | HTTP server, routing |
| Runtime | Tokio | 1.54.1 (`full`) | Async runtime |
| Database | PostgreSQL | 16+ (local), 17-bookworm (Docker) | Nguồn dữ liệu duy nhất |
| SQL toolkit | SQLx | `=0.8.6` (pin chính xác) | Query runtime, migration runner |
| JSON | serde / serde_json | 1.0.230 / 1.0.157 | Serialization, arbitrary precision |
| Gzip | flate2 | 1 | Nén response catalog |
| UUID | uuid | 1 (v4) | Request ID |
| URL parsing | url | 2 | CORS origin canonicalization |
| IP network | ipnet | 2 | Trusted proxy CIDR |
| HTTP body | http-body-util | 0.1 | Body giới hạn, streaming |
| Compression layer | tower-http | 0.6 (`compression-gzip`) | Nén response chung |
| Logging | tracing / tracing-subscriber | 0.1 / 0.3 | Structured logging, access log |
| Swagger UI | utoipa-swagger-ui | `=9.0.2` (pin chính xác) | Swagger UI vendored |
| Dotenv | dotenvy | 0.15.7 | Đọc `.env` từ thư mục hiện tại |
| Temp file | tempfile | 3 | Test config source |
| Build tool | Cargo | — | Build, test, clippy, fmt |
| Task runner | Bun | — | Lệnh tắt (`package.json` scripts) |
| Container | Docker | multi-stage build | Rust release builder + Debian runtime |
| CI/CD | GitHub Actions | — | CI (fmt, clippy, test, build) + Deploy |
| Release | release-plz | 0.5.0 | Version, changelog, tag, GitHub Release |
| Benchmark | bun scripts/bench.js | — | HTTP benchmark 30 giây / 10.000 request |
| Acceptance test | Rust `#[cfg(test)]` + `tests/postgres_dataset.rs` | — | DB riêng `vietgeo_verify`, binary thật |

### 3.1 Dependency quan trọng (xem `Cargo.toml`)

`sqlx = "=0.8.6"` và `utoipa-swagger-ui = "=9.0.2"` là **pin chính xác**; nâng version là thay đổi có chủ đích (xem AGENTS.md). `sqlx` dùng runtime `query*` (không có macro `query!`, không có `.sqlx`), lỗi SQL chỉ lộ khi chạy. Luôn bind tham số, không nối chuỗi từ input.

### 3.2 Lý do lựa chọn công nghệ

- **Rust + Axum + SQLx + PostgreSQL:** Hiệu năng cao, type-safe, chỉ đọc → phù hợp API danh mục đọc nhiều ghi ít.
- **SQLx runtime query:** Tránh compile-time macro kiểm tra SQL, phù hợp khi schema được quản lý bằng migration riêng.
- **Cache RAM (không Redis):** Giảm độ phức tạp vận hành, dữ liệu danh mục nhỏ (~14.149 dòng, v1 tree ~1.1 MB).
- **Bun làm task runner:** Thay cho Makefile/script shell trên Windows, không cần `bun install`.

---

## 4. System Architecture

### 4.1 Kiến trúc tổng thể

```mermaid
flowchart LR
    Client([Client / API Gateway]) -->|HTTP| API[Axum HTTP Server]
    API --> Middleware[Middleware: Policy, CORS, Rate Limit, Access Log, Client IP]
    Middleware --> Router[Router: /api/v1/*, /api/v2/*, /api/cv/*, /health, /ready, /docs]
    
    Router --> Catalog[Catalog Module: v1 + v2]
    Router --> Conversion[Conversion Module]
    Router --> Health[Health Module]
    Router --> Docs[Documentation Module]
    
    Catalog --> Snapshot[Snapshot Store: RAM cache]
    Catalog --> Pool[(PostgreSQL Pool)]
    Conversion --> Pool
    Health --> Pool
    
    CLI[CLI: migrate_database, catalog_data] --> Pool
    
    subgraph Data
        Pool
        V1[(administrative_units_v1)]
        V2[(administrative_units_v2)]
        Types[(unit_types)]
        Conv[(administrative_conversion_*)]
    end
    
    Pool -.-> V1
    Pool -.-> V2
    Pool -.-> Types
    Pool -.-> Conv
    
    Snapshot -.->|READ ONLY| Pool
```

### 4.2 Luồng xử lý request

1. **Connection:** TCP listener bind tại `APP_HOST:APP_PORT` (mặc định `127.0.0.1:3000`).
2. **Middleware policy (`src/middleware/policy.rs`):**
   - Sinh `X-Request-ID` (UUIDv4), ghi đè header cùng tên từ client.
   - Rate limit token bucket (mỗi IP trên mỗi instance), `/health` và `/ready` không tính quota.
   - Admission control: semaphore `max_in_flight` (mặc định 128), `/ready` có 4 slot riêng, `/health` bỏ qua. Hết slot → `503 SERVER_BUSY`, `Retry-After: 1`.
   - Body size limit (`HTTP_MAX_BODY_BYTES`, mặc định 16 KiB).
   - Request timeout (`HTTP_REQUEST_TIMEOUT_MS`, mặc định 10s).
   - CORS, security headers, access log.
3. **Router (`src/modules/router.rs`):** Ghép routes từ health, catalog, conversion, documentation. Fallback `404`, method-not-allowed `405`.
4. **Handler:** Đọc HTTP request qua extractor (`ApiPath`, `ApiQuery`, `ApiJson`, `AcceptEncoding`), gọi `service.rs`.
5. **Service:** Logic nghiệp vụ, quyết định dùng snapshot RAM hay SQL fallback, build response.
6. **Repository:** Truy vấn PostgreSQL qua `sqlx::query*`, bind tham số.
7. **Response:** `CatalogJson` (plain + lazy gzip), envelope lỗi chuẩn, `X-Request-ID` trên mọi response.

### 4.3 Phân chia lớp (Handler / Service / Repository / DTO / Model)

Theo `docs/architecture/api.md`:

| Lập | File | Vai trò |
|---|---|---|
| `handler.rs` | Đọc HTTP, gọi service, mã hóa response |
| `service.rs` | Nghiệp vụ: snapshot vs SQL, build tree/path, validation |
| `repository.rs` | SQL query, map `PgRow` → `UnitRow`, `SnapshotRow` |
| `dto.rs` | Kiểu dữ liệu trao đổi (`CatalogJson`, `LocaleQuery`, response envelope) |
| `model.rs` | Kiểu nội bộ (`UnitRow`, `Catalog`, `Locale`, level constants) |

Tên file và thư mục Rust dùng `snake_case`. `mod.rs` khai báo và giới hạn những gì module công khai.

### 4.4 Module và quan hệ

```
src/
  main.rs                  → entry point, tokio::main
  server.rs                → khởi tạo config, logging, pool, snapshots, serve axum
  lib.rs                   → crate root, module declarations
  config/                  → cấu hình: app, http, log, pool, server, source (.env)
  database/                → connect_pool, connect_session, PgPool options
  logging/                 → subscriber, rotating file, queue, health monitor
  middleware/              → policy, access_log, cors, rate_limit, client_ip
  response/                → ApiError, ApiResponse, Envelope, business_code, validation
  modules/
    router.rs              → ghép tất cả route, ApiState
    extractors.rs          → ApiJson, ApiQuery, ApiPath, AcceptEncoding
    catalog/               → catalog chung: router, handler, service, repository, dto, model, query, cache_metrics, snapshot/
    catalog/v1/            → repository, projection, dto (3 cấp)
    catalog/v2/            → repository, projection, dto (2 cấp)
    catalog/snapshot/      → store, mod, response_cache, tests (RAM snapshot)
    conversion/            → router, handler, service, repository, model, dto, lookup_addresses.sql
    documentation/         → router, handler (OpenAPI, Swagger UI)
    health/                → router, handler, service, repository, dto (/ , /health, /ready)
  bin/
    migrate_database.rs    → CLI chạy migration
    catalog_data/          → CLI import-all / export JSON
```

### 4.5 Thành phần dùng chung

- `src/modules/ApiState`: `PgPool`, `Arc<CacheMetrics>`, `Arc<SnapshotStore>`.
- `src/response/`: Hợp đồng lỗi và envelope dùng cho tất cả module.
- `src/modules/catalog/model.UnitRow`: Dùng chung bởi v1 và v2.
- `src/modules/catalog/snapshot.SnapshotStore`: Quản lý snapshot RAM cho cả hai catalog.
- `src/modules/catalog/cache_metrics.CacheMetrics`: Đếm hit/miss của JSON cache (2 slot: `v1_tree`, `v2_tree`).

### 4.6 Nguyên tắc thiết kế

- **Read-only API:** Không có endpoint ghi/sửa/xóa qua HTTP.
- **Fail fast at startup:** Nếu không kết nối được PostgreSQL lúc khởi động, API thoát.
- **Immutable snapshot:** Snapshot RAM bất biến theo generation; lỗi generation check/refresh trả lỗi DB, không phục vụ snapshot cũ.
- **Parameterized queries:** Luôn bind tham số, không nối chuỗi từ input (tránh SQL injection).
- **Conventional Commits:** `feat(convert): ...`, prefix quyết định mức tăng version.

---

## 5. Database Design

### 5.1 Schema hiện tại (sau migration 0017)

Schema được xây dựng qua 17 migration (`migrations/0001_*.sql` đến `0017_add_catalog_slug_indexes.sql`). Migration đã áp dụng là **bất biến** (SQLx checksum), không sửa file cũ, chỉ thêm file mới.

Bảng chính (xem `docs/architecture/api.md`):

| Bảng | Mô tả |
|---|---|
| `public.administrative_units_v1` | Danh mục v1 (3 cấp): `level`, `code`, `name`, `full_name`, `type`, `parent_code`, `slug`, `name_en`, `id` |
| `public.administrative_units_v2` | Danh mục v2 (2 cấp): cùng 7 cột nghiệp vụ + `name_en`, `id` |
| `public.unit_types` | Danh mục loại đơn vị dùng chung: `key`, `level_v1`, `level_v2`, `source_label`, `label_en`, `name_suffix_en` |
| `public.province_details_v2` | Hồ sơ bổ sung tỉnh v2: `unit_id`, `reported_child_count` |
| `public.ward_details_v2` | Hồ sơ bổ sung xã v2: `unit_id`, `postal_code`, `area_km2`, `reported_population`, `legal_document_id` |
| `public.legal_documents_v2` | Trích dẫn pháp lý: `id`, `source_citation` |
| `public.administrative_conversion_units` | Đơn vị đối chiếu chuyển đổi: `catalog`, `level`, `code`, `full_name`, `province_code`, `district_code`, `has_gap` |
| `public.administrative_conversion_edges` | Cặp mã cũ ↔ mới: `old_code`, `new_code`, `relationship`, `scope`, `source_id`, `reference`, `note`, `effective_on` |
| `public.administrative_conversion_sources` | Nguồn đối chiếu: `id`, `title`, `url` |

### 5.2 Cấu trúc chi tiết bảng đơn vị (xem migration 0011, 0012)

Cả hai bảng `administrative_units_v1` và `administrative_units_v2` có cùng bảy cột nghiệp vụ:

| Cột | Kiểu | Mô tả |
|---|---|---|
| `id` | `BIGINT GENERATED ALWAYS AS IDENTITY` | Khóa chính, nội bộ, không xuất JSON |
| `level` | `SMALLINT` | Cấp: v1 `1/2/3` (tỉnh/huyện/xã), v2 `1/2` (tỉnh/xã) |
| `code` | `TEXT` | Mã chính thức, giữ số 0 đầu: 2/3/5 chữ số |
| `name` | `TEXT` | Tên hiển thị ngắn (v2: bỏ danh xưng) |
| `full_name` | `TEXT` | Tên đầy đủ có danh xưng |
| `type` | `TEXT` | Khóa loại (`province`, `ward`, `special_zone`, ...) |
| `parent_code` | `TEXT NULLABLE` | Mã đơn vị cha trực tiếp; `NULL` ở cấp tỉnh |
| `slug` | `TEXT GENERATED ALWAYS` | Sinh từ `name` bởi hàm PostgreSQL `public.administrative_unit_slug(name)` |
| `name_en` | `TEXT GENERATED ALWAYS` | Sinh từ `name` bởi hàm `public.administrative_unit_name_en(name, type)` |

Constraint quan trọng:
- `(level, code)` là duy nhất trong mỗi bảng.
- Khóa ngoại `(parent_level, parent_code)` tham chiếu `(level, code)` trong cùng bảng (`MATCH FULL`); cấp tỉnh cả hai `NULL`.
- `type` cùng `level` tham chiếu `unit_types(key, level_v1)` hoặc `(key, level_v2)`.

### 5.3 Index

| Index | Bảng | Mục đích |
|---|---|---|
| `administrative_units_v1_parent_idx` | v1 | `(parent_code, code)` WHERE parent_code IS NOT NULL |
| `administrative_units_v1_slug_idx` | v1 | `(slug)` — migration 0017, hỗ trợ tra slug |
| `administrative_units_v2_parent_idx` | v2 | `(parent_code, code)` WHERE parent_code IS NOT NULL |
| `administrative_units_v2_slug_en_idx` | v2 | `(public.administrative_unit_slug(name_en))` — migration 0017 |
| `unit_types_pkey` | unit_types | `(key)` |

### 5.4 Cách lưu dữ liệu đơn vị hành chính

- **V1:** 63 tỉnh, 696 huyện, 10.035 xã (tổng 10.794). Mã 2/3/5 chữ số, giữ số 0 đầu. Có 6 nhóm tên huyện trùng và 18 nhóm tên xã trùng trong cùng cha (khác loại/full_name), giữ nguyên.
- **V2:** 34 tỉnh, 3.321 xã/phường/đặc khu. Mã 2/5 chữ số. Không có cấp huyện.
- `slug` do PostgreSQL sinh (hàm `administrative_unit_slug`), không phải khóa duy nhất, có thể trùng.
- `name_en` do PostgreSQL sinh (hàm `administrative_unit_name_en`), chuẩn hóa Unicode NFC, bỏ dấu nháy, xóa prefix `TP. ` cho `central_city`.

### 5.5 Cách lưu lịch sử chuyển đổi địa giới

Có ba bảng độc lập (`migration 0013`):

| Bảng | Vai trò |
|---|---|
| `administrative_conversion_sources` | Nguồn dữ liệu (Nghị quyết, workbook Cục Thống kê, v.v.) |
| `administrative_conversion_units` | Định danh tại hai danh mục đã đối chiếu |
| `administrative_conversion_edges` | Liên kết mã v1 và v2 nhiều-nhiều, quan hệ (`merged`, `split`, `renamed`, `adjusted`, `unchanged`, `reclassified`), phạm vi (`whole`, `partial`), văn bản căn cứ |

Hồ sơ tách khỏi vòng lặp thay toàn bộ các bảng tra cứu khi import. API đọc kiểm tra mã, cấp, tên đầy đủ và cấp cha của hồ sơ với danh mục đang nạp; một mã tái sử dụng không tự tạo quan hệ. Quan hệ và căn cứ **không xuất ra API gateway** (chỉ trả mảng địa chỉ đích).

### 5.6 Quản lý phiên bản dataset

- `0015` và `0016` là migration seed dữ liệu chuẩn, chỉ nạp khi bảng tương ứng trống.
- Không có thư mục hoặc lệnh seed riêng.
- Migration `0014` (dữ liệu chuyển đổi) sinh từ `scripts/build-conversion-migration.py` (workbook pin SHA-256), không sửa tay.
- Các DB đã dùng `0015` cho schema địa chỉ hoặc đã nạp seed `0020`–`0021` từ thư mục cũ **không tương thích** với bộ này.
- SQLx theo dõi migration qua `_sqlx_migrations` checksum; không sửa migration đã áp dụng.

### 5.7 Quy trình import/export

- **Migration:** `migrate_database migrations` chạy theo số phiên bản, mỗi migration trong transaction, chỉ forward transactional.
- **Import JSON:** `catalog_data import-all <dir>` — v1 trong một transaction, v2 trong một transaction riêng. Nếu v2 thất bại, v1 đã commit vẫn được giữ. Slug được PostgreSQL sinh, importer từ chối slug sai. Kiểm tra `reported_child_count` khớp số xã thực tế.
- **Export JSON:** `catalog_data export <dir>` — đọc snapshot PostgreSQL, chuẩn bị đủ năm file trong thư mục tạm cùng filesystem, công bố bằng rename (atomic). Không ghi đè đích đã có.

### 5.8 Cơ chế kiểm tra tính toàn vẹn dữ liệu

- `check_child_counts`: `reported_child_count` của tỉnh phải khớp số xã thực tế trong `administrative_units_v2`.
- FK `(parent_level, parent_code)` tham chiếu `(level, code)` trong cùng bảng ngăn cha mồ côi.
- Check constraint trên `level` và độ dài `code` (2/3/5 chữ số).
- `unit_types` kiểm tra `key` hợp lệ cho mỗi `level`.
- Slug được importer kiểm tra theo giá trị PostgreSQL sinh.

### 5.9 Rủi ro hiệu suất và mở rộng database

- Bảng catalog nhỏ (~14.149 dòng, ~9 MB), chính sách index hiện tại đủ cho hot path khi snapshot bật.
- SQL fallback (khi `CATALOG_CACHE_TTL_SECONDS=0`) quét bảng nếu thiếu index slug — đã bổ sung index slug ở migration 0017.
- Pool mặc định min 2 / max 10; acquire timeout 5s. Tính tổng kết nối của các instance và dự phòng cho nhập dữ liệu và quản trị.
- Không dùng Redis; cache RAM reset khi restart, counter hit/miss theo process.

---

## 6. Business Logic

### 6.1 Quy tắc phân loại đơn vị hành chính

| Cấp | V1 (trước 01/07/2025) | V2 (từ 01/07/2025) |
|---|---|---|
| 1 | Tỉnh (57), Thành phố trực thuộc TW (6) | Tỉnh (25), Thành phố trực thuộc TW (9) |
| 2 | Huyện (508), Quận (49), Thị xã (52), Thành phố thuộc tỉnh (85), Thành phố thuộc TP TW (2) | — (bị loại) |
| 2 | — | Xã/Phường/Đặc khu trực thuộc tỉnh |
| 3 | Xã (7.692), Phường (1.726), Thị trấn (617) | — |

Tổng v1: 10.794 đơn vị; tổng v2: 3.355 đơn vị (34 tỉnh + 3.321 xã).

### 6.2 Sự khác biệt dữ liệu trước và sau 01/07/2025

- **Trước 01/07/2025 (v1):** Mô hình ba cấp, cấp huyện tồn tại, mã huyện 3 chữ số, mã xã 5 chữ số.
- **Từ 01/07/2025 (v2):** Mô hình hai cấp, không có cấp huyện, xã/phường/đặc khu trực thuộc tỉnh, mã xã 5 chữ số. 63 mã tỉnh v1 đối chiếu sang 34 mã tỉnh v2 theo Nghị quyết 202/2025/QH15.

### 6.3 Logic xử lý v1 và v2

Cả hai dùng chung lớp `catalog/` nhưng có projection riêng:

- `catalog/v1/projection.rs`: `build_tree` (tỉnh → huyện → xã), `build_path` (province, district, ward).
- `catalog/v2/projection.rs`: `build_tree` (tỉnh → xã), `build_path` (province, ward).

`Catalog::Historical` = v1, `Catalog::Current` = v2.

### 6.4 Cách xử lý mã đơn vị hành chính

- Mã là chuỗi ASCII, giữ nguyên số 0 đầu (ví dụ `01`, `001`, `00008`).
- Validation: `is_code(text, width)` kiểm tra `text.len() == width` và tất cả bytes là ASCII digit.
- V1: tỉnh 2, huyện 3, xã 5. V2: tỉnh 2, xã 5.
- Mã sai định dạng → `422` với `errors.code = ["Use a valid code or slug"]`.
- Mã đúng định dạng nhưng không tồn tại → `404`.
- `parent_code` không tồn tại → `[]` (không phải `404`).

### 6.5 Cách xử lý tên địa phương

- `name`: tên hiển thị ngắn; v2 bỏ danh xưng (ví dụ `Ngọc Hà` thay vì `Phường Ngọc Hà`).
- `full_name`: tên có danh xưng (ví dụ `Phường Ngọc Hà`).
- `name_en`: tên tiếng Anh, chuẩn hóa NFC, bỏ dấu, xóa prefix `TP. ` cho `central_city`.
- `local=vn`: trả tên và slug tiếng Việt.
- `local=en`: trả tên không dấu, tên đầy đủ và nhãn loại tiếng Anh; slug tạo từ tên tiếng Anh.

### 6.6 Cách xử lý parent_code

- Cấp tỉnh: `parent_code = NULL`.
- Cấp con: `parent_code` là mã đơn vị cha trực tiếp.
- FK `MATCH FULL`: cấp con phải có cha tồn tại trong cùng bảng.
- Tra cứu con theo `parent_code`; slug cha khớp nhiều đơn vị → hợp nhất con của tất cả cha khớp, sắp theo mã tăng dần.

### 6.7 Quy tắc chuyển đổi địa chỉ cũ sang mới

Xem `docs/api/conversion.md`:

- `POST /api/cv/old-to-new`: gửi `province_code` (2 chữ số), `district_code` (3, tùy chọn), `ward_code` (5, tùy chọn). Tra đơn vị sâu nhất được gửi. Có thể gửi mã xã mà không gửi mã huyện. Nếu gửi đủ mã, chúng phải thuộc cùng địa chỉ. Trả mảng địa chỉ v2.
- `POST /api/cv/new-to-old`: gửi `province_code` (2 chữ số) và `ward_code` (5 chữ số), đều bắt buộc. Mã xã phải thuộc tỉnh đã gửi. Trả mảng địa chỉ v1.
- Không tự chọn đích cho xã bị chia; nếu mã xã cũ có nhiều đơn vị liên quan trong v2, trả tất cả (không chọn một).
- Header `X-Conversion-Status`: `mapped`, `no_mapping`, hoặc `incomplete`.
- Quan hệ và văn bản căn cứ lưu trong bảng đối chiếu nhưng **không xuất ra API**.

### 6.8 Trường hợp không tìm thấy dữ liệu

| Tình huống | Status | Mô tả |
|---|---|---|
| Cha không khớp (tra con) | `404` | Mã/slug cha không tồn tại |
| Cha tồn tại, không có con | `[]` | Mảng rỗng, không phải 404 |
| Đơn vị `/path` không tồn tại | `404` | |
| Danh mục v2 chưa nạp | `503 DATASET_UNAVAILABLE` | |
| DB không sẵn sàng | `503 DATABASE_UNAVAILABLE` / `NOT_READY` | |

### 6.9 Xử lý dữ liệu sai định dạng

- Query lạ hoặc trùng → `400 BAD_REQUEST`.
- `local` khác `vn`/`en` → `422` với `errors.local = ["Use vn or en"]`.
- Code/slug sai định dạng → `422` với `errors.code = ["Use a valid code or slug"]`.
- Body không phải JSON (conversion) → `415 UNSUPPORTED_MEDIA_TYPE`.
- Body quá lớn → `413 PAYLOAD_TOO_LARGE`.

### 6.10 Chuẩn hóa và bản địa hóa

- Slug: viết thường, bỏ dấu và ký tự đặc biệt, dùng `-` giữa từ, không bắt đầu/kết thúc bằng `-`, không có `--`, 1–120 ký tự, chỉ `a-z`, `0-9`, `-`.
- Slug do PostgreSQL sinh (`public.administrative_unit_slug`), Rust không tự viết lại chuyển ngữ hoặc slug.
- Tra cứu theo slug so với slug của `local` đang chọn (`vn` so cột `slug` sinh từ tên tiếng Việt; `en` so slug sinh từ tên tiếng Anh).
- Slug có thể trùng; snapshot hỗ trợ `HashMap<slug, Vec<index>>`.

### 6.11 Quy tắc nghiệp vụ không được phép thay đổi tùy tiện

1. API chỉ đọc; không thêm endpoint ghi/sửa/xóa danh mục.
2. Migration đã áp dụng là bất biến; không sửa file cũ, không sửa `_sqlx_migrations`.
3. `sqlx` dùng runtime query, luôn bind tham số, không nối chuỗi từ input.
4. `docs/api/openapi.yaml` viết手册, nhúng lúc compile bằng `include_str!`; sửa endpoint phải sửa YAML rồi build lại.
5. Thêm route: đăng ký trong `router.rs` của module, ghép ở `src/modules/router.rs`.
6. Layout module: `handler.rs` / `service.rs` / `repository.rs` / `dto.rs` / `model.rs`.
7. Message lỗi trả client nằm ở `src/response/business_code.rs`, không hard-code trong handler.
8. `slug` do PostgreSQL sinh, importer từ chối slug sai.
9. `0015` và `0016` chỉ nạp khi bảng tương ứng trống.
10. `0014` sinh từ script Python, không sửa tay.

---

## 7. API Specification

### 7.1 Toàn bộ endpoint

| Method | Path | Query | Mô tả | Status thành công |
|---|---|---|---|---|
| GET | `/` | — | Trang chủ, `data: "VietGeo Api"` | 200 |
| GET | `/health` | — | Liveness, không truy vấn DB | 200 |
| GET | `/ready` | — | Readiness, kiểm tra DB + dữ liệu | 200 / 503 |
| GET | `/openapi.yaml` | — | OpenAPI spec | 200 |
| GET | `/docs` | — | Swagger UI | 200 |
| GET | `/api/v1/` | `local` | Toàn bộ cây v1 | 200 (mảng) |
| GET | `/api/v1/p/{code}` | `local` | Con huyện của tỉnh | 200 / 404 / [] |
| GET | `/api/v1/d/{code}` | `local` | Con xã của huyện | 200 / 404 / [] |
| GET | `/api/v1/d/{code}/path` | `local` | Chuỗi cha cấp huyện | 200 / 404 |
| GET | `/api/v1/w/{code}/path` | `local` | Chuỗi cha cấp xã | 200 / 404 |
| GET | `/api/v2/` | `local` | Toàn bộ cây v2 | 200 (mảng) |
| GET | `/api/v2/p/{code}` | `local` | Con xã của tỉnh | 200 / 404 / [] |
| GET | `/api/v2/w/{code}/path` | `local` | Chuỗi cha cấp xã | 200 / 404 |
| POST | `/api/cv/old-to-new` | `local` | Chuyển v1 → v2 | 200 (mảng), header `X-Conversion-Status` |
| POST | `/api/cv/new-to-old` | `local` | Chuyển v2 → v1 | 200 (mảng), header `X-Conversion-Status` |

### 7.2 Query parameter

Chỉ nhận `?local=vn|en` (mặc định `vn`). Query khác hoặc trùng (kể cả `slug`, `type`, `sort`, `parent_code`, `limit`, `offset`) → `400`.

### 7.3 Request/Response

- v1/v2 thành công trả **mảng JSON trần** (không envelope, không phân trang).
- Lỗi dùng envelope: `{"success":false,"code":"...","message":"..."}`, có thể có `errors`.
- Đơn vị có 5 trường: `code`, `name`, `full_name`, `type`, `slug`.
- `type` mặc định là nhãn tiếng Việt (ví dụ `Phường`), không phải khóa (`ward`).
- `local=en`: tên và nhãn loại tiếng Anh.

### 7.4 HTTP Status Code

| Code | Ý nghĩa |
|---|---|
| 200 | Thành công |
| 400 | Query lạ/trùng, không giải mã path/query |
| 404 | Đường dẫn không tồn tại, cha không tồn tại, đơn vị `/path` không tồn tại |
| 405 | Phương thức không được hỗ trợ |
| 413 | Vượt giới hạn body |
| 415 | Body không phải JSON (conversion) |
| 422 | Sai `local`, sai cấu trúc, thiếu mã, sai định dạng, sai quan hệ |
| 429 | Hết quota rate limit |
| 503 | Hết slot (`SERVER_BUSY`), DB không có (`DATABASE_UNAVAILABLE`), chưa sẵn sàng (`NOT_READY`), dataset chưa nạp (`DATASET_UNAVAILABLE`) |
| 504 | Vượt thời gian xử lý |

### 7.5 Error response envelope

Tất cả lỗi dùng `src/response/envelope.rs`: `{"success":false,"code":"...","message":"...","errors":{...}}`. `Cache-Control: no-store` trên phản hồi lỗi. `429` và `503 SERVER_BUSY` có `Retry-After`.

Mọi phản hồi có `X-Request-ID` (UUIDv4 do server sinh). CORS chỉ cho origin đã cấu hình, không cho credential.

### 7.6 API versioning

- `/api/v1/` và `/api/v2/` là phiên bản endpoint,决定合同.
- Version phần mềm (`0.4.0` trong `Cargo.toml`) quản lý bởi release-plz, tăng theo Conventional Commits.
- Thay đổi hợp đồng API không tương thích phải có footer `BREAKING CHANGE:` trong commit.

### 7.7 Localization

- `?local=vn|en`, mặc định `vn`.
- `type` trong response là nhãn đã bản địa hóa (ví dụ `Phường`), nhưng filter `?type=` và dataset dùng khóa kỹ thuật (`ward`). Không "đồng bộ" hai thứ này.

### 7.8 Swagger và tài liệu API

- `docs/api/openapi.yaml` viết手册, nhúng lúc compile bằng `include_str!` trong `src/modules/documentation/handler.rs`.
- Swagger UI vendored qua `utoipa-swagger-ui`, CSP cùng origin.
- `bun run postman:sync` đọc OpenAPI để đồng bộ Postman collection.

### 7.9 Điểm không đồng nhất giữa OpenAPI và implementation

Không phát hiện mâu thuẫn rõ rệt trong phần đã đọc. OpenAPI (810 dòng) mô tả đầy đủ endpoint v1, v2, conversion, service. Cần so sánh chi tiết từng endpoint nếu muốn xác minh 100%.

---

## 8. Cache & Performance

### 8.1 Cơ chế cache hiện tại

Snapshot danh mục nằm trong RAM (`src/modules/catalog/snapshot/`):

- Mỗi phiên bản (v1, v2) có một snapshot bất biến theo generation cho cả `vn` và `en`.
- Loader dùng biểu thức PostgreSQL của SQL fallback cho tên, tên đầy đủ, nhãn loại và slug; Rust không tự viết lại chuyển ngữ hoặc slug.
- Tree/children/path và HEAD dùng snapshot; v2 rỗng vẫn trả `503 DATASET_UNAVAILABLE`.
- Snapshot có chỉ mục theo cấp/mã, cấp/slug, chỉ mục con theo chỉ số đơn vị cha; thứ tự cây giữ nguyên thứ tự SQL.
- Chuỗi tổ tiên được dựng sẵn cho `/path`.

### 8.2 Khởi tạo và làm mới cache

- `CATALOG_REFRESH_INTERVAL_MS` mặc định `1000`: trong cửa sổ này request dùng RAM, không truy vấn DB. Hết cửa sổ, một khóa single-flight theo phiên bản kiểm tra `MAX(id)` một lần; nếu generation đổi, chưa có snapshot hoặc hết TTL thì nạp đồng thời cả hai locale rồi thay snapshot nguyên khối.
- Interval `0` kiểm tra generation mỗi request.
- `CATALOG_CACHE_TTL_SECONDS` mặc định `300`; đặt `0` để tắt snapshot và đọc trực tiếp PostgreSQL.
- Sau import, dữ liệu mới có thể trễ tối đa interval cộng thời gian nạp.
- Lỗi generation check hoặc refresh trả lỗi DB, không phục vụ snapshot cũ cho request đó.

### 8.3 Cache invalidation

- Đổi generation loại bỏ toàn bộ snapshot và response cache cũ.
- Mỗi lần import thay toàn bộ danh mục bằng ID tự sinh mới trong một giao dịch.
- `CATALOG_CACHE_TTL_SECONDS=0` bypass hoàn toàn snapshot và giữ SQL trực tiếp.
- Nếu cập nhật trực tiếp SQL ngoài importer, reset sequence hoặc phục hồi DB mà vẫn chạy API, phải đặt interval `0`, tắt cache trước hoặc khởi động lại mọi replica.

### 8.4 Luồng truy vấn khi cache bật và tắt

| Trạng thái | Luồng truy vấn |
|---|---|
| Cache bật (TTL > 0) | Trong cửa sổ refresh: đọc RAM, không SQL. Hết cửa sổ: kiểm tra `MAX(id)` 1 query, nếu generation đổi thì nạp snapshot (2 locale). |
| Cache tắt (TTL = 0) | Mỗi request chạy SQL trực tiếp PostgreSQL. |
| Fallback (snapshot None) | Chạy SQL `tree_rows`, `children_by_code/slug`, `path` trực tiếp. |

### 8.5 Response cache (JSON)

- JSON thành công serialize một lần và tái sử dụng theo khóa gồm route, cấp và giá trị tra cứu (cây phân biệt GET/HEAD).
- Mỗi snapshot giới hạn 128 response và tổng 16 MiB JSON; khi đầy dọn cache rồi chèn, payload quá giới hạn không được cache.
- Lỗi không được cache.
- `gzip` được precompress lazy (OneLock), chỉ nén khi client chấp nhận gzip.

### 8.6 Connection pool

- Mặc định min 2 / max 10, phục vụ refresh, SQL fallback và conversion.
- Hot path trong cửa sổ refresh không chiếm kết nối.
- Acquire mặc định 5s (bao gồm queue, handshake và kiểm tra kết nối), timeout khởi tạo riêng 5s.
- SQLx acquire warning > 2s; dùng `LOG_LEVEL=trace` ngắn hạn.

### 8.7 Thống kê cache

Lưu trong `LOG_DIRECTORY/vietgeo-log-health.json`, mục `cache`: `hits`, `misses`, `hit_rate_percent`, hai slot `v1_tree`, `v2_tree`. Hai slot đếm JSON cache của GET cây mặc định `local=vn`; HEAD và truy vấn khác không làm tăng. Monitor cập nhật khoảng 1 giây khi số liệu đổi. Counter theo process, reset khi restart.

### 8.8 Benchmark hiện có

`bun scripts/bench.js http://127.0.0.1:3000` (30 giây hoặc 10.000 request/case, `BENCH_*`). Kết quả được ghi nhận trong `docs/audit-2026-12-24.md`. Không đưa ra kết luận về hiệu suất nếu chưa có số liệu kiểm chứng trong ngữ cảnh hiện tại.

---

## 9. Testing Strategy

### 9.1 Loại test

| Loại | Vị trí | Mô tả |
|---|---|---|
| Unit test | Inline `#[cfg(test)]` trong source | `cargo test --locked` chạy, **không** chạy acceptance test |
| Acceptance test | `tests/postgres_dataset.rs` | Cần DB Postgres mới, riêng, tên `vietgeo_verify`, host IP loopback tường minh, thư mục scratch ngoài repo |
| Database test | `tests/postgres_dataset/` | Kiểm tra lịch sử migration schema và seed, mốc nâng cấp 0001–0010 |
| API test | `tests/postgres_dataset/api/` | 12 endpoint v1/v2, conversion, scénarios |
| Benchmark | `scripts/bench.js` | HTTP benchmark |

### 9.2 Quy trình chạy test

```sh
# Unit test (không cần PostgreSQL riêng)
cargo test --locked --all-features

# Acceptance test (cần DB riêng vietgeo_verify + thư mục scratch ngoài repo)
VIETGEO_TEST_DATABASE_URL=<url> VIETGEO_TEST_SCRATCH=<dir> \
  cargo test --locked --test postgres_dataset -- --ignored --test-threads=1 --nocapture
```

Test spawn binary thật và chạy migration/import lên DB đó → tuyệt đối không trỏ vào DB project.

### 9.3 Quy tắc kiểm tra trước khi merge

Xem AGENTS.md:
```
cargo fmt --all -- --check →
cargo clippy --locked --all-targets --all-features -- -D warnings →
cargo test --locked --all-features →
cargo build --locked --release
```

CI chạy clippy với `-D warnings` trên Rust 1.100.

### 9.4 Phần chưa có test

- Không có integration test riêng ngoài acceptance test.
- Không có test cho các hành vi rate limit dưới burst lớn (test có sẵn cho backpressure).
- Không có test cho production logging dưới tải thực.

### 9.5 Rủi ro khi thay đổi code

- Thêm migration mới phải cập nhật `tests/postgres_dataset/migration.rs` (xem AGENTS.md).
- Thay đổi SQL repository có thể chỉ lộ lỗi khi chạy (sqlx runtime query, không có macro `query!`).
- Thay đổi OpenAPI YAML phải build lại để nhúng vào binary.

---

## 10. DevOps & Deployment

### 10.1 Dockerfile và Docker Compose

- `Dockerfile`: multi-stage build (Rust 1.100-slim builder + Debian bookworm runtime), runtime UID/GID `10001`, không phải root. Healthcheck `/ready`.
- `compose.yaml`: PostgreSQL 17-bookworm, API, migrate (profile tools), catalog (profile tools), mạng bridge `vietgeo_network`, secret file-based.
- `deploy/docker-compose.yml`: mẫu cho VPS, dịch vụ `api` và `migrate`.

### 10.2 Cấu hình môi trường

- `.env` được đọc từ **thư mục hiện tại** (`Path::new(".env")`), biến môi trường tiến trình thắng `.env`. `bunfig.toml` tắt auto-load `.env` của Bun.
- Không còn Redis, `REDIS_*`, `ACTIVE_SNAPSHOT_TTL_MS`.
- Trong container, `DATABASE_URL` do `deploy/docker-entrypoint.sh` dựng từ `DB_*` + `DB_PASSWORD_FILE`; đặt cả hai sẽ bị từ chối.

### 10.3 Khởi động ứng dụng

```sh
cargo run --locked --bin vietgeo_api
```
Mặc định nghe `http://127.0.0.1:3000`.

### 10.4 Chạy migration

```sh
cargo run --locked --bin migrate_database -- migrations
```
Chạy trực tiếp PostgreSQL, không qua transaction pooling. API không migrate/import lúc khởi động.

### 10.5 Import dữ liệu

```sh
cargo run --locked --bin catalog_data -- import-all ./catalog-export
```
Sau migrations, chỉ dùng khi thay danh mục hiện có.

### 10.6 Quy trình build release

- `cargo build --locked --release` (hoặc `bun run build`).
- release-plz quản lý version, changelog, Git tag, GitHub Release. Không tự sửa `version` trong `Cargo.toml`.
- Publish: không publish lên crates.io (`publish = false` trong `Cargo.toml`).

### 10.7 GitHub Actions

- `.github/workflows/ci.yml`: kiểm tra PR vào `main` và push `main` trên Rust 1.100, bao gồm acceptance test với PostgreSQL riêng.
- `.github/workflows/deploy.yml`: chỉ chạy sau CI thành công của push lên `main`, build image `sha-<commit>`, deploy qua digest qua SSH.

### 10.8 Quản lý version và release

- `main` là nhánh phát hành duy nhất.
- Conventional Commits quyết định mức tăng version (feat=MINOR, fix/perf=PATCH, breaking=MAJOR).
- `0.x` không tự nâng lên `1.0.0` theo quy tắc release-plz; breaking change đầu tiên cần `release-plz set-version 1.0.0` trên nhánh riêng.

### 10.9 Logging và monitoring

- Log: terminal `stderr` và `logs/vietgeo-api`; `LOG_LEVEL=trace|debug|info|warn|error`.
- Access logs có target `vietgeo_api::access`; không ghi raw query, body, header bí mật.
- Monitor độc lập ghi `LOG_DIRECTORY/vietgeo-log-health.json` khi counter đổi và heartbeat mỗi 10s.
- `/health` liveness không truy vấn DB; `/ready` readiness kiểm tra DB + dữ liệu.

### 10.10 Lưu ý quan trọng khi triển khai production

- Không commit `.env`, `.env.docker`, `secrets/`, `logs/`, `exported-catalogs/`.
- Không chạy `docker compose down -v` trên DB cần giữ.
- Không chạy migration/import lên DB đang phục vụ khi chưa backup.
- TLS và giới hạn kết nối/header đặt tại ingress (Nginx mẫu trong `deploy/nginx.conf`, chưa commit production).
- Reverse proxy nên giới hạn quyền gọi `/ready` nếu không cần công khai.

---

## 11. Source Code Structure

### 11.1 Cây thư mục (chỉ các mục có ý nghĩa kỹ thuật)

```
vietgeo_api/
├── README.md                      # Vận hành, deploy, nạp dữ liệu (nguồn sự thật)
├── AGENTS.md                      # Quy ước dự án (nguồn sự thật)
├── Cargo.toml                     # Dependency, version 0.4.0
├── Cargo.lock                     # Lock dependency
├── package.json                   # Lệnh tắt Bun (dev, start, migrate, test, bench, ...)
├── release-plz.toml               # Cấu hình release-plz
├── CHANGELOG.md                   # Changelog
├── Dockerfile                     # Multi-stage build Rust + Debian
├── compose.yaml                   # Docker Compose local
├── bunfig.toml                    # Tắt auto-load .env của Bun
├── .env.example                   # Mẫu .env local (không commit .env thực)
├── .env.docker.example            # Mẫu .env Docker
├── .gitignore                     # Bỏ target, logs, .env, secrets, exported-catalogs
├── docs/
│   ├── PROJECT_CONTEXT.md         # Tài liệu này
│   ├── api/
│   │   ├── v1.md                  # Hợp đồng API v1
│   │   ├── v2.md                  # Hợp đồng API v2
│   │   ├── conversion.md          # Hợp đồng API chuyển đổi
│   │   └── openapi.yaml           # OpenAPI 3.1 spec (810 dòng)
│   ├── architecture/
│   │   └── api.md                 # Kiến trúc, schema, cache
│   ├── data-audit.md              # Báo cáo kiểm toán dữ liệu
│   ├── audit-2026-12-24.md        # Báo cáo audit kỹ thuật gần nhất
│   └── production-readiness.md    # Báo cáo rehearsal production
├── migrations/                    # 17 migration SQL (bất biến, SQLx checksum)
│   ├── 0001_create_dataset_registry.sql
│   ├── 0002_create_administrative_units.sql
│   ├── ... (0003–0016)
│   └── 0017_add_catalog_slug_indexes.sql
├── scripts/
│   ├── bench.js                   # HTTP benchmark
│   ├── build-conversion-migration.py # Dựng migration 0014 từ workbook
│   ├── sync-postman.js            # Đồng bộ Postman
│   ├── read-api.js                # Kiểm tra API sẵn sàng
│   └── release-pr.py
├── src/
│   ├── main.rs                    # Entry point
│   ├── lib.rs                     # Crate root
│   ├── server.rs                  # Khởi tạo server, pool, snapshots
│   ├── config/                    # Cấu hình (.env, pool, http, log, server)
│   ├── database/                  # Kết nối PostgreSQL (PgPool)
│   ├── logging/                   # Logging, rotating file, health monitor
│   ├── middleware/                # Policy, access_log, cors, rate_limit, client_ip
│   ├── response/                  # ApiError, ApiResponse, envelope, business_code, validation
│   ├── modules/
│   │   ├── router.rs              # Ghép routes, ApiState
│   │   ├── extractors.rs          # ApiJson, ApiQuery, ApiPath, AcceptEncoding
│   │   ├── catalog/               # Catalog chung + v1 + v2 + snapshot
│   │   ├── conversion/            # Chuyển đổi địa chỉ
│   │   ├── documentation/         # OpenAPI + Swagger UI
│   │   └── health/                # /, /health, /ready
│   └── bin/
│       ├── migrate_database.rs    # CLI migration
│       └── catalog_data/          # CLI import-all / export JSON
└── tests/
    └── postgres_dataset/          # Acceptance test (cần DB riêng)
```

### 11.2 Vai trò file quan trọng (already detailed in section 4.3)

### 11.3 Quy ước đặt tên

- Tên file và thư mục Rust: `snake_case`.
- Identifier, tên bảng/cột, commit message: tiếng Anh.
- Tài liệu, comment, output CLI: tiếng Việt.
- Conventional Commits: `feat(convert): ...`, `fix(catalog): ...`.

### 11.4 File không nên sửa tùy tiện

- `migrations/*.sql` đã áp dụng (bất biến, SQLx checksum).
- `docs/api/openapi.yaml` (sửa phải build lại).
- `scripts/build-conversion-migration.py` (sinh migration 0014, không sửa tay).
- `src/response/business_code.rs` (nơi duy nhất định nghĩa message lỗi).
- `Cargo.toml` (version do release-plz quản lý, sqlx/utoipa pin chính xác).

---

## 12. Coding Conventions

Tổng hợp từ AGENTS.md và source code:

### 12.1 Công nghệ bắt buộc sử dụng

- Rust 2024 edition, kiểm tra trên Rust 1.100.
- Axum, SQLx (`=0.8.6`), Tokio, serde, tracing.
- PostgreSQL làm nguồn dữ liệu duy nhất; không Redis.

### 12.2 Kiến trúc phải tuân thủ

- Layout module: `handler.rs` / `service.rs` / `repository.rs` / `dto.rs` / `model.rs`.
- Thêm route: đăng ký trong `router.rs` của module, ghép ở `src/modules/router.rs`.
- SQL dùng `sqlx::query*` runtime, luôn bind tham số, không nối chuỗi từ input.

### 12.3 Quy tắc tổ chức file

- `snake_case` cho tên file/thư mục.
- `mod.rs` khai báo và giới hạn những gì module công khai.
- `router.rs` đăng ký phương thức/URL; `handler.rs` đọc HTTP và gọi `service`; `repository.rs` truy vấn PostgreSQL.
- `model.rs` cho kiểu nội bộ; `dto.rs` cho dữ liệu trao dịch.

### 12.4 Quy tắc đặt tên

- Identifier, tên bảng/cột: tiếng Anh.
- Commit message: tiếng Anh, Conventional Commits.
- Tài liệu, comment, output CLI: tiếng Việt.

### 12.5 Quy tắc database và migration

- Migration đã áp dụng là bất biến: không sửa file cũ, không sửa `_sqlx_migrations`; thêm `00NN_*.sql` mới.
- Migration mới phải cập nhật `tests/postgres_dataset/migration.rs`.
- `0014` sinh từ `scripts/build-conversion-migration.py`, không sửa tay.
- `0015` và `0016` chỉ nạp khi bảng tương ứng trống.
- Slug do PostgreSQL sinh (`public.administrative_unit_slug`), importer từ chối slug sai.

### 12.6 Quy tắc API contract

- v1/v2 trả mảng JSON trần khi thành công: không envelope, không phân trang.
- Lỗi dùng envelope trong `src/response/`.
- Tra theo mã: trả mảng đúng 1 phần tử; mã sai định dạng → 400/422; mã đúng định dạng nhưng không tồn tại → 404; `parent_code` không tồn tại → `[]`.
- `?local=vn|en` (mặc định `vn`). `type` trong response là nhãn đã bản địa hóa, filter `?type=` và dataset dùng khóa kỹ thuật.
- `docs/api/openapi.yaml` viết手册, nhúng lúc compile; sửa endpoint phải sửa YAML rồi build lại.

### 12.7 Quy tắc xử lý lỗi

- Message lỗi trả client nằm ở `src/response/business_code.rs`, tiếng Anh; không hard-code trong handler.
- Tất cả phản hồi có `X-Request-ID`.
- Phản hồi lỗi có `Cache-Control: no-store`; `429` và `503 SERVER_BUSY` có `Retry-After`.

### 12.8 Quy tắc testing

- Unit test nằm inline `#[cfg(test)]`; `cargo test --locked` không chạy acceptance test.
- Acceptance test cần DB mới riêng `vietgeo_verify`, không trỏ vào DB project.
- Thêm migration mới phải cập nhật test acceptance.

### 12.9 Quy trình verify trước khi hoàn thành

```
cargo fmt --all -- --check →
cargo clippy --locked --all-targets --all-features -- -D warnings →
cargo test --locked --all-features →
cargo build --locked --release
```

### 12.10 Các hành động bị cấm

- Không sửa migration đã áp dụng.
- Không hard-code message lỗi trong handler.
- Không thêm endpoint ghi/sửa/xóa danh mục.
- Không nối chuỗi input vào SQL.
- Không commit `.env`, `secrets/`, `logs/`, `exported-catalogs/`.
- Không chạy `docker compose down -v` trên DB cần giữ.

### 12.11 File cần đọc trước khi thay đổi từng khu vực

| Khu vực | File cần đọc |
|---|---|
| Route v1/v2 | `src/modules/catalog/router.rs`, `dto.rs`, `query.rs` |
| Thứ tự tra cứu, lỗi danh mục rỗng | `src/modules/catalog/service.rs` |
| SQL danh mục, cấu trúc cây | `src/modules/catalog/v1/repository.rs`, `v2/repository.rs`, `projection.rs` |
| Snapshot RAM, response cache | `src/modules/catalog/snapshot/store.rs`, `response_cache.rs`, `mod.rs` |
| Chuyển đổi địa chỉ | `src/modules/conversion/`, `lookup_addresses.sql` |
| `/`, `/health`, `/ready` | `src/modules/health/` |
| OpenAPI / Swagger | `src/modules/documentation/`, `docs/api/openapi.yaml` |
| Middleware / lỗi | `src/middleware/policy.rs`, `src/response/error.rs`, `business_code.rs` |
| Cấu hình | `src/config/`, `.env.example` |
| Database | `src/database/mod.rs`, `migrations/` |

---

## 13. Technical Debt & Risks

Dựa trên `docs/audit-2026-12-24.md` và source code. Chỉ ghi nhận vấn đề có bằng chứng.

### 13.1 Critical

Không có vấn đề critical được ghi nhận trong audit gần nhất.

### 13.2 High

| # | Vấn đề | Bằng chứng | Mức độ |
|---|---|---|---|
| 1 | Thiếu index cho lookup slug (v1 cột `slug`, v2 expression `administrative_unit_slug(name_en)`) → query fallback quét bảng khi TTL=0 | `docs/audit-2026-12-24.md` mục 1, migration 0017 đã bổ sung | High |
| 2 | gzip nén lại mỗi request cho payload lớn (v1 tree ~1.1 MB) → chi phí CPU ~30ms/request | `docs/audit-2026-12-24.md` mục 3, đã precompress trong `CatalogJson` | High |

### 13.3 Medium

| # | Vấn đề | Bằng evidence | Mức độ |
|---|---|---|---|
| 1 | ResponseCache linear scan + clear-all khi vượt limit | `docs/audit-2026-12-24.md` mục 2, đã đổi sang HashMap + LRU | Medium |
| 2 | LogWriter block request thread khi queue đầy (1024 records) | `docs/audit-2026-12-24.md` mục 6, có test backpressure, chưa đổi | Medium |
| 3 | `.env` rate limit mặc định 10/s burst 20 → client burst nhỏ bị 429 | `.env.example`, `docs/audit-2026-12-24.md` mục 7 | Medium |

### 13.4 Low

| # | Vấn đề | Bằng evidence | Mức độ |
|---|---|---|---|
| 1 | Log lỗi sqlx thiếu nội dung lỗi (`%error`) | `src/response/error.rs`, đã sửa trong audit | Low |
| 2 | `children_slug` sort lại mỗi lần (minor) | `docs/audit-2026-12-24.md` mục 5 | Low |

### 13.5 Rủi ro bảo mật

- Không hard-code secret; `.env` không commit, secret qua Docker secrets file-based.
- SQL injection: luôn bind tham số, không nối chuỗi từ input.
- CORS: chỉ origin đã cấu hình, không wildcard/credential.
- Trusted proxy: mặc định rỗng, chỉ cấu hình proxy do mình kiểm soát.
- TLS và giới hạn kết nối/header đặt tại ingress.

### 13.6 Rủi ro hiệu suất

- Pool mặc định min 2/max 10; cần tính tổng kết nối của các instance.
- Cache RAM reset khi restart; counter theo process.
- Không dùng Redis; không clustering.

### 13.7 Thiếu sót về testing

- Không có integration test riêng ngoài acceptance test.
- Không có test production logging dưới tải thực.
- Acceptance test cần DB riêng, không chạy trong CI mặc định (`--ignored`).

### 13.8 Bất đồng giữa code và tài liệu

Không phát hiện mâu thuẫn rõ rệt trong phần đã đọc. Cần xác minh chi tiết nếu mở OpenAPI từng endpoint.

---

## 14. Roadmap & Future Possibilities

Đây là phần **đề xuất**, chưa tồn tại trong code. Không được mô tả như đã tồn tại.

### 14.1 Mở rộng API

- Thêm endpoint chi tiết một đơn vị (`GET /api/v1/{p,d,w}/{code}`, `GET /api/v2/{p,w}/{code}`).
- Thêm phân trang cho toàn bộ cây.
- Thêm tìm kiếm theo tên tự do (trừu tượng, cần chỉ mục full-text).
- Thêm endpoint tra cứu theo tên (không chỉ mã/slug).

### 14.2 Cải thiện khả năng tìm kiếm và chuyển đổi địa chỉ

- Hỗ trợ tra cứu địa chỉ đường phố, tọa độ.
- Cải thiện xử lý xã bị chia (chọn một destinations theo quy tắc rõ ràng).
- Trả về quan hệ và văn bản căn cứ trong conversion response (hiện chỉ trả mảng địa chỉ).

### 14.3 Mở rộng dữ liệu hành chính

- Cập nhật dữ liệu theo các Nghị quyết mới (62/2026/QH16, 478/NQ-UBTVQH16 v.v.).
- Hỗ trợ nhiều mốc thời gian dữ liệu.

### 14.4 Cải thiện hiệu suất

- Thêm index cho các truy vấn thường dùng nếu cần.
- Tối ưu pool size theo instance.
- Thêm monitoring chi tiết hơn.

### 14.5 SDK

- SDK cho Rust (crate trên crates.io).
- SDK cho JavaScript/TypeScript (package trên npm).

### 14.6 Tài liệu developer

- Cải thiện OpenAPI examples.
- Thêm hướng dẫn tích hợp.

### 14.7 CI/CD và tự động hóa release

- Cải thiện release-plz workflow.
- Thêm automated release notes.

---

## 15. Important Technical Decisions

| Quyết định | Bằng evidence | Lý do (nếu có trong tài liệu) |
|---|---|---|
| Rust 2024 + Axum + SQLx + PostgreSQL | `Cargo.toml`, `README.md` | Hiệu năng cao, chỉ đọc, type-safe |
| Cache RAM (không Redis) | `docs/architecture/api.md`, AGENTS.md | Giảm độ phức tạp vận hành, dữ liệu nhỏ |
| SQLx runtime query (không macro `query!`) | AGENTS.md | Lỗi SQL chỉ lộ khi chạy, phù hợp migration riêng |
| `openapi.yaml` viết手册, `include_str!` lúc compile | AGENTS.md | Sửa endpoint phải sửa YAML rồi build lại |
| Migration bất biến (SQLx checksum) | AGENTS.md | Không sửa file cũ, không sửa `_sqlx_migrations` |
| `slug` do PostgreSQL sinh | `migrations/0010`, AGENTS.md | Importer từ chối slug sai, tính slug tập trung ở DB |
| `0015`/`0016` chỉ nạp khi bảng trống | `migrations/0015`, `0016`, README | Tránh ghi đè dữ liệu đã có |
| `0014` sinh từ script Python | `scripts/build-conversion-migration.py`, AGENTS.md | Workbook pin SHA-256, không sửa tay |
| `type` trả nhãn tiếng Việt (không phải khóa) | `docs/api/v1.md`, `v2.md` | Thay đổi với client hiện hữu,ocumented rõ |
| Rate limit token bucket per IP per instance | `src/middleware/rate_limit.rs` | Một bucket mỗi IP trên mỗi instance |
| `/ready` có 4 slot riêng, `/health` bỏ qua in-flight | `src/middleware/policy.rs` | Readiness ưu tiên cao, liveness không chặn |
| Không publish crates.io (`publish = false`) | `Cargo.toml` | Version phần mềm, không publish package Rust |

---

## 16. Unknowns & Questions for Project Owner

1. **Version mục tiêu:** Hiện tại `0.4.0`. Kế hoạch nâng lên `1.0.0` khi nào? (release-plz quy tắc `0.x` không tự nâng MAJOR)
2. **Production database:** PostgreSQL version thực tế trên VPS, backup strategy, monitoring bên ngoài.
3. **Rate limit production:** `10/s burst 20` có đủ cho tải thực không? Cần điều chỉnh?
4. **CORS origins:** `CORS_ALLOWED_ORIGINS` đang trống trong `.env.example`; production cần liệt kê origin nào?
5. **Trusted proxy:** `TRUSTED_PROXY_CIDRS` đang trống; production có reverse proxy nào không?
6. **OpenAPI vs implementation:** Cần so sánh chi tiết từng endpoint để xác nhận không có bất đồng?
7. **SDK:** Có kế hoạch publish crate Rust / package npm không? (`publish = false` hiện tại)
8. **Backup/restore:** Quy trình backup PostgreSQL production và diễn tập khôi phục đã được thiết lập chưa?
9. **Monitoring ngoài:** Cảnh báo heartbeat stale, queue log, pool acquire được thiết lập như thế nào?
10. **TLS/Ingress:** Nginx mẫu `deploy/nginx.conf` đã được áp dụng production chưa?

---

## 17. AI Coding Guidelines

Tài liệu này giúp AI Coding Agent làm việc trong dự án mà không phá vỡ định hướng hiện tại.

### 17.1 Công nghệ bắt buộc sử dụng

- Rust 2024 edition, toolchain Rust 1.100 (CI kiểm tra trên version này).
- Axum cho HTTP server, SQLx cho PostgreSQL, Tokio cho async runtime.
- PostgreSQL là nguồn dữ liệu duy nhất; không thêm Redis hoặc cache khác nếu không được chủ dự án duyệt.
- `sqlx = "=0.8.6"` và `utoipa-swagger-ui = "=9.0.2"` pin chính xác; không nâng version nếu không có quyết định có chủ đích.

### 17.2 Kiến trúc phải tuân thủ

- Layout module: `handler.rs` (HTTP) / `service.rs` (nghiệp vụ) / `repository.rs` (SQL) / `dto.rs` (dữ liệu trao đổi) / `model.rs` (kiểu nội bộ).
- Thêm route: đăng ký trong `router.rs` của module, ghép ở `src/modules/router.rs`.
- Danh mục chung ở `src/modules/catalog/`; phần riêng từng phiên bản ở `catalog/v1/` và `catalog/v2/`.
- Không thêm lớp trung gian không cần thiết (ví dụ module tài liệu không có service/repository).

### 17.3 Quy tắc tổ chức file

- Tên file/thư mục Rust: `snake_case`.
- `mod.rs` khai báo và giới hạn những gì module công khai.
- `router.rs` đăng ký phương thức/URL; `handler.rs` đọc HTTP và gọi `service`; `repository.rs` truy vấn PostgreSQL.
- `model.rs` cho kiểu nội bộ; `dto.rs` cho dữ liệu trao dịch.
- Không tạo file mới ngoài cấu trúc này nếu không cần thiết.

### 17.4 Quy tắc đặt tên

- Identifier, tên bảng/cột, commit message: tiếng Anh.
- Tài liệu, comment, output CLI: tiếng Việt.
- Commit message tuân theo Conventional Commits (`feat(catalog): ...`, `fix(convert): ...`).

### 17.5 Quy tắc database và migration

- Migration đã áp dụng là bất biến: **không sửa file cũ, không sửa `_sqlx_migrations`**; thêm `00NN_*.sql` mới.
- Thêm migration mới: **bắt buộc cập nhật `tests/postgres_dataset/migration.rs`**.
- `0014_seed_administrative_conversions.sql` sinh từ `scripts/build-conversion-migration.py` (workbook pin SHA-256): **không sửa tay**.
- `0015` và `0016` chỉ nạp khi bảng tương ứng trống.
- Slug do PostgreSQL sinh (`public.administrative_unit_slug`), importer từ chối slug sai.
- SQL dùng `sqlx::query*` runtime (không macro `query!`, không `.sqlx`): lỗi SQL chỉ lộ khi chạy. Luôn bind tham số, **không nối chuỗi từ input**.

### 17.6 Quy tắc API contract

- v1/v2 trả **mảng JSON trần** khi thành công: không envelope, không phân trang.
- Lỗi dùng envelope trong `src/response/` (`ApiError`, `ApiResponse`, `Envelope`, `business_code.rs`).
- Tra theo mã: trả mảng đúng 1 phần tử; mã sai định dạng → 400/422; mã đúng nhưng không tồn tại → 404; `parent_code` không tồn tại → `[]`.
- `?local=vn|en` (mặc định `vn`). Query khác hoặc trùng → 400.
- `type` trong response là nhãn đã bản địa hóa (ví dụ `Phường`); filter `?type=` và dataset dùng khóa kỹ thuật (`ward`). Không "đồng bộ" hai thứ này.
- Sửa endpoint: **phải sửa `docs/api/openapi.yaml` rồi build lại** (nhúng bằng `include_str!` tại compile time).
- Message lỗi trả client nằm ở `src/response/business_code.rs`, tiếng Anh; **không hard-code trong handler**.

### 17.7 Quy tắc xử lý lỗi

- Tất cả phản hồi có `X-Request-ID` (UUIDv4 do server sinh).
- Phản hồi lỗi có `Cache-Control: no-store`; `429` và `503 SERVER_BUSY` có `Retry-After`.
- CORS chỉ cho origin đã cấu hình, không cho credential.
- Rate limit: một bucket mỗi IP trên mỗi instance; `/health` và `/ready` không tính quota.
- Admission: `/health` bỏ qua in-flight, `/ready` có 4 slot riêng, các route khác dùng semaphore `max_in_flight` (mặc định 128).

### 17.8 Quy tắc testing

- Unit test nằm inline `#[cfg(test)]`; `cargo test --locked` không chạy acceptance test.
- Acceptance test cần DB Postgres mới, riêng, tên `vietgeo_verify`, host IP loopback tường minh, thư mục scratch ngoài repo. Tuyệt đối không trỏ vào DB project.
- Thêm migration mới: cập nhật `tests/postgres_dataset/migration.rs`.
- Mọi thay đổi hành vi phải có test tương ứng (unit hoặc acceptance).

### 17.9 Quy trình verify trước khi hoàn thành

```
cargo fmt --all -- --check →
cargo clippy --locked --all-targets --all-features -- -D warnings →
cargo test --locked --all-features →
cargo build --locked --release
```

CI chạy clippy với `-D warnings` trên Rust 1.100. Không bỏ `-D warnings`.

### 17.10 Các hành động bị cấm

| Hành động | Lý do |
|---|---|
| Sửa migration đã áp dụng | SQLx checksum, `_sqlx_migrations` theo dõi |
| Hard-code message lỗi trong handler | Nằm ở `src/response/business_code.rs` |
| Thêm endpoint ghi/sửa/xóa danh mục | API chỉ đọc, dữ liệu vào qua migration/importer |
| Nối chuỗi input vào SQL | SQL injection, SQLx bind tham số |
| Commit `.env`, `secrets/`, `logs/`, `exported-catalogs/` | `.gitignore`, bảo mật |
| Chạy `docker compose down -v` trên DB cần giữ | Xóa dữ liệu PostgreSQL |
| Chạy migration/import lên DB đang phục vụ chưa backup | Rủi ro mất dữ liệu |
| Sửa `docs/api/openapi.yaml` không build lại | YAML nhúng vào binary lúc compile |
| Sửa `Cargo.toml` version trực tiếp | release-plz quản lý version |

### 17.11 File cần đọc trước khi thay đổi từng khu vực

| Khu vực | File cần đọc |
|---|---|
| Route v1/v2 | `src/modules/catalog/router.rs`, `dto.rs`, `query.rs` |
| Thứ tự tra cứu, lỗi danh mục rỗng | `src/modules/catalog/service.rs` |
| SQL danh mục, cấu trúc cây | `src/modules/catalog/v1/repository.rs`, `v2/repository.rs`, `projection.rs` |
| Snapshot RAM, response cache | `src/modules/catalog/snapshot/store.rs`, `response_cache.rs`, `mod.rs` |
| Chuyển đổi địa chỉ | `src/modules/conversion/`, `lookup_addresses.sql` |
| `/`, `/health`, `/ready` | `src/modules/health/` |
| OpenAPI / Swagger | `src/modules/documentation/`, `docs/api/openapi.yaml` |
| Middleware / lỗi | `src/middleware/policy.rs`, `src/response/error.rs`, `business_code.rs` |
| Cấu hình | `src/config/`, `.env.example` |
| Database | `src/database/mod.rs`, `migrations/` |
| Acceptance test | `tests/postgres_dataset.rs`, `tests/postgres_dataset/migration.rs` |

---

## Kết thúc tài liệu

Tài liệu này được viết dựa trên source code và tài liệu thực tế của dự án VietGeo API tại thời điểm khảo sát. Không có source code, database, cấu hình hoặc migration nào bị thay đổi trong quá trình viết tài liệu này.