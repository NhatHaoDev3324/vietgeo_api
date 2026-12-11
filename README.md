# VietGeo API

REST API đọc dữ liệu đơn vị hành chính Việt Nam: tra cứu tỉnh/xã, quan hệ trực thuộc, ánh xạ cũ–mới và so sánh snapshot đã công bố. Stack: Rust, Tokio, Axum, SQLx, PostgreSQL, Redis và `tracing`. Nguồn và điều khoản: [DATASET-NOTICE](DATASET-NOTICE), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

## Chạy trên máy phát triển

1. Cài Rust stable (edition 2024; dự án kiểm tra trên Rust 1.100), PostgreSQL 16+ và tùy chọn Redis. Windows dùng Rust MSVC với Visual Studio Build Tools. `cargo fetch --locked` tải dependency đã khóa.
2. Cài và chạy PostgreSQL, tạo database `vietgeo` và role truy cập. Local mới có thể dùng các lệnh `psql` sau với tài khoản quản trị:
   ```sql
   CREATE ROLE vietgeo LOGIN;
   \password vietgeo
   CREATE DATABASE vietgeo OWNER vietgeo;
   ```
   Không chạy lại câu tạo role/database nếu đã có. Production tách role sở hữu schema, importer có quyền ghi và API chỉ đọc. Dùng kết nối riêng, TLS `sslmode=verify-full` theo CA của DB.
3. Chạy Redis trên loopback. Ví dụ dùng Redis 8 có hỗ trợ:
   ```sh
   docker run --name vietgeo-redis -d -p 127.0.0.1:6379:6379 redis:8-alpine redis-server --maxmemory 128mb --maxmemory-policy allkeys-lru
   redis-cli -h 127.0.0.1 ping
   ```
   Nếu đã có Redis cục bộ, dùng service đó, không mở thêm cổng. Production dùng Redis riêng có ACL/TLS (`rediss://`) và giới hạn bộ nhớ; không công khai cổng Redis hoặc PostgreSQL. Đặt `REDIS_CACHE_ENABLED=false` nếu không dùng cache.
4. Nếu chưa có `.env`, sao chép [`.env.example`](.env.example) sang `.env` và điền `DATABASE_URL` với URL-encoding cho các ký tự đặc biệt trong mật khẩu. Biến tiến trình ghi đè `.env`; không lưu secret trong Git. Production có thể mount `.env` rỗng và cấp biến qua môi trường.
5. Chạy migrations. Dùng cùng binary cho mọi runner để dùng chung advisory lock. Migration và importer cần kết nối PostgreSQL trực tiếp, không qua transaction pooling.
   ```sh
   cargo run --locked --bin migrate_database -- migrations
   ```
6. Import hoặc kiểm tra snapshot hiện có theo hướng dẫn dưới đây, rồi chạy:
   ```sh
   cargo run --locked --bin vietgeo_api
   ```
   Mặc định API nghe tại `http://127.0.0.1:3000`: [Swagger UI](http://127.0.0.1:3000/docs), [liveness](http://127.0.0.1:3000/health), [readiness](http://127.0.0.1:3000/ready). Windows nếu linker không ghi được vào `target`, trong PowerShell đặt `$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'VietGeo\cargo-target'` trước lệnh Cargo.

## Phát hành dữ liệu

```sh
cargo run --locked --bin import_dataset -- plan --data data --version dcv-2026-11-02-v3
cargo run --locked --bin import_dataset -- apply --data data --version dcv-2026-11-02-v3 --expect-active none --expect-sha256 <hash>
```

Thay `<hash>` bằng `sha256` từ preview thành công. `plan` chỉ đọc: kiểm tra `unit_diffs`, `mapping_counts`, `warnings`. Dùng `base_version` làm `--expect-active` (`none` nếu chưa có). Với `source_changed`/`stale_base`, lập preview mới. Nếu mất kết nối quanh commit, chạy lại lệnh để đối chiếu audit. Replay bản đã nhập trả `skipped`, không đổi bản active.

Không sửa byte của migration đã phát hành. Nếu checksum lệch, khôi phục đúng artifact cũ rồi tạo migration mới. Kiểm tra `_sqlx_migrations` trước khi chạy lại một migration chưa xác nhận commit. Server không chạy migration hoặc import khi khởi động. `absent` không đồng nghĩa hết hiệu lực; các mapping chưa định danh vẫn được giữ. `built_on` và `law_coverage_through` không phải ngày hiệu lực. Importer không sửa `data/`, không suy ra sự kiện pháp lý.

## Endpoint

Tất cả đều là `GET`; xem [hợp đồng v1](docs/api/v1.md) hoặc [OpenAPI](docs/api/openapi.yaml) để biết query và schema.

| Endpoint | Dùng để |
|---|---|
| `/` | Tương thích client cũ |
| `/health`, `/ready` | Liveness và readiness |
| `/docs`, `/openapi.yaml` | Swagger UI và OpenAPI |
| `/api/v1/administrative-units` | Liệt kê, lọc (`level=1` cho tỉnh, `level=2` cho xã), tìm theo mã/tên |
| `/api/v1/administrative-units/{code}` | Chi tiết |
| `/api/v1/administrative-units/{code}/children` | Danh sách trực thuộc |
| `/api/v1/legacy-units`, `/api/v1/mappings` | Danh mục cũ và ánh xạ hai chiều |
| `/api/v1/datasets`, `/api/v1/datasets/current` | Các snapshot và metadata active |
| `/api/v1/datasets/versions/{version}` | Metadata theo version |
| `/api/v1/datasets/versions/{version}/changes?from={base}` | Chênh lệch hai snapshot |

## Cấu hình và vận hành

- **Log:** terminal `stderr` và `logs/vietgeo-api`; `LOG_LEVEL=trace|debug|info|warn|error`. Access logs có target `vietgeo_api::access`; PowerShell: `Get-Content logs/vietgeo-api -Wait | Select-String 'vietgeo_api::access'`. Tra lỗi theo `X-Request-ID`. Rotation theo `LOG_MAX_SIZE_MB` (mặc định 10 MiB, giữ nguyên dòng cắt ngưỡng), lưu `LOG_MAX_FILES` file tính cả file active; archive có đuôi thời gian. Mỗi process dùng thư mục log riêng. `Ctrl+C`/Unix `SIGTERM` dừng nhận request, drain và flush log.
- **Redis TTL:** các biến `REDIS_*_TTL_SECONDS` trong [`.env.example`](.env.example) tách chi tiết/tỉnh, danh sách, tra cứu mã và metadata. Cache hit vẫn tra snapshot từ PostgreSQL để thấy bản publish mới ngay. Redis lỗi: xem WARN; API tự dùng PostgreSQL và thử kết nối lại khi có request sau cooldown. Dùng `REDIS_KEY_PREFIX` riêng khi nhiều môi trường dùng chung Redis. Không dùng `FLUSHDB` để invalidation.
- **PostgreSQL:** giới hạn pool, startup connect và acquire timeout cấu hình riêng. Nếu không kết nối được lúc start, API thoát; kiểm tra service, host/port, role, `DATABASE_URL`. Nếu DB mất trong khi chạy, `/health` vẫn trả 200, `/ready` trả 503; `/ready` cũng trả 503 nếu chưa import bản active. API không coi cache là nguồn thay thế DB.
- **Rate limit:** `RATE_LIMIT_REQUESTS_PER_SECOND=10`, `RATE_LIMIT_BURST_SIZE=20`; một bucket mỗi IP trên mỗi instance. `/health` và `/ready` không tính quota; reverse proxy nên giới hạn quyền gọi `/ready` nếu không cần công khai. Nhiều instance: áp dụng limit dùng chung tại gateway nếu cần ngân sách toàn cụm. `TRUSTED_PROXY_CIDRS` mặc định rỗng; chỉ cấu hình IP/CIDR của proxy kiểm soát được và cho proxy thiết lập/append XFF đúng. Với Cloudflare, xác thực nguồn tại ingress rồi chuyển IP đã xác thực qua XFF; API không tin `CF-Connecting-IP` trực tiếp.
- **HTTP:** `CORS_ALLOWED_ORIGINS` chỉ nhận danh sách origin HTTP(S) chính xác, không wildcard/credential. `HTTP_REQUEST_TIMEOUT_MS`, `HTTP_MAX_BODY_BYTES` giới hạn việc xử lý và nhận body. Request lỗi vẫn ghi access log, nhưng không ghi raw path không match, query, body hay header bí mật; User-Agent chỉ lưu họ client.

## Kiểm tra

```sh
cargo fmt --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets
cargo test --locked
```

Acceptance test PostgreSQL dùng **database mới, riêng biệt**, tên `vietgeo_verify`, trên một IP loopback tường minh. Tạo thư mục tạm bên ngoài repo, cấu hình `VIETGEO_TEST_DATABASE_URL` và `VIETGEO_TEST_SCRATCH`; thêm `VIETGEO_TEST_REDIS_URL` trỏ Redis loopback kiểm thử nếu cần kiểm tra TTL, cache hit và chuyển bản. Không dùng database project. Chạy:

```sh
cargo test --locked --test postgres_dataset -- --ignored --test-threads=1 --nocapture
```

## Cấu trúc

`src/api/` router, module đơn vị/lịch sử/dataset (handler, DTO, service và repository); `src/server.rs` vòng đời server; `src/middleware/` chính sách HTTP; `src/cache/` Redis; `src/logging.rs` logging; `src/config/` và `src/database/` cấu hình/pool; `src/response/` envelope và validation; `src/bin/` CLI; `migrations/` schema; `data/` dataset gốc; `tests/` acceptance. Xem [kiến trúc vận hành](docs/architecture/api.md).
