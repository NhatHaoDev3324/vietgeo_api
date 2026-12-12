# VietGeo API

REST API chỉ đọc danh mục đơn vị hành chính Việt Nam: **v1** cho mô hình tỉnh → huyện → xã trước 01/07/2025; **v2** cho mô hình tỉnh → xã từ 01/07/2025. Stack: Rust, Tokio, Axum, SQLx, PostgreSQL, Redis và `tracing`. Nguồn và điều khoản: [Giấy phép dữ liệu](#giấy-phép-dữ-liệu).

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
4. Sao chép [`.env.example`](.env.example) sang `.env` nếu cần và điền `DATABASE_URL` với URL-encoding cho các ký tự đặc biệt trong mật khẩu. API chỉ đọc `.env` ở thư mục chạy hiện tại. Biến tiến trình ghi đè `.env`; production có thể cấp biến qua môi trường mà không cần file. Không lưu secret trong Git.
5. Chạy migrations. Dùng cùng binary cho mọi runner để dùng chung advisory lock. Migration và importer cần kết nối PostgreSQL trực tiếp, không qua transaction pooling.
   ```sh
   cargo run --locked --bin migrate_database -- migrations
   ```
6. Nạp danh mục v1 và, nếu chưa có snapshot v2 active, công bố snapshot đầu tiên theo mục [Nạp và xuất dữ liệu](#nạp-và-xuất-dữ-liệu) (hoặc gộp cả hai bước kèm migrations bằng `bun run dataset:import-all` — xem [Lệnh tắt với Bun](#lệnh-tắt-với-bun)). Sau đó chạy:
   ```sh
   cargo run --locked --bin vietgeo_api
   ```
   Mặc định API nghe tại `http://127.0.0.1:3000` (đổi cổng bằng `APP_PORT` trong `.env`): [Swagger UI](http://127.0.0.1:3000/docs), [liveness](http://127.0.0.1:3000/health), [readiness](http://127.0.0.1:3000/ready). Windows nếu linker không ghi được vào `target`, trong PowerShell đặt `$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'VietGeo\cargo-target'` trước lệnh Cargo.

### Lệnh tắt với Bun

Nếu đã cài Bun, chạy từ thư mục gốc dự án. Không cần `bun install`. `bun run ready` đọc `APP_HOST`/`APP_PORT` từ `.env` ở thư mục gốc (biến môi trường của tiến trình được ưu tiên hơn); không cấu hình thì dùng mặc định local `127.0.0.1:3000`.

| Khi nào dùng | Lệnh Bun | Lệnh trực tiếp |
|---|---|---|
| Bật API local | `bun run dev` | `cargo run --locked --bin vietgeo_api` |
| Chạy API bản tối ưu | `bun run start` | `cargo run --locked --release --bin vietgeo_api` |
| Kiểm tra API đã sẵn sàng | `bun run ready` | `Invoke-RestMethod http://127.0.0.1:3000/ready` (thay `3000` bằng `APP_PORT` trong `.env` nếu khác mặc định) |
| Nạp danh mục v1 | `bun run dataset:import-v1` | `cargo run --locked --bin catalog_data -- import-v1 data/v1` |
| Import lại cả v1 + v2 trong một lệnh | `bun run dataset:import-all` | `bun scripts/import-all.js` (migrate → import-v1 → plan v2 → apply v2; xem [Công bố snapshot v2](#công-bố-snapshot-v2)) |
| Xuất JSON hai danh mục | `bun run dataset:export` | `cargo run --locked --bin catalog_data -- export data` |
| Kiểm tra code sau khi sửa | `bun run check` | `cargo check --locked --all-targets` |
| Chạy test | `bun run test` | `cargo test --locked` |
| Cập nhật schema khi có migration mới | `bun run migrate` | `cargo run --locked --bin migrate_database -- migrations` |

```powershell
bun run dataset:plan --version vietgeo-2026-11-02-v5
bun run dataset:apply --version vietgeo-2026-11-02-v5 --expect-active BASE_VERSION --expect-sha256 SHA256_TU_PLAN
```

Thay các giá trị giữ chỗ bằng kết quả preview theo phần bên dưới.

Để import lại cả v1 và v2 bằng một lệnh (tự chạy migrations, import v1, rồi plan + apply v2 với `sha256`/`base_version` lấy từ preview), dùng `bun run dataset:import-all`. Khóa version v2 mặc định suy từ `data/manifest.json` thành `vietgeo-<built_on>-v<format_version>`; khi nội dung `data/` đã đổi mà muốn khóa riêng, truyền `--version <key-mới>`. Chạy lại trên DB đã có dữ liệu là idempotent: v1 ghi lại toàn bộ, v2 trùng khóa + nội dung trả `skipped`. Thêm `--dry-run` để chỉ xem các lệnh sẽ chạy, `--skip-migrate` để bỏ bước migrations. `bunfig.toml` tắt tự động nạp `.env` của Bun để các script dùng đúng cơ chế cấu hình của VietGeo như khi chạy Cargo trực tiếp.

### Đồng bộ Postman local

Cấp `POSTMAN_API_KEY`, `POSTMAN_COLLECTION_ID` và `POSTMAN_FOLDER_ID` qua biến môi trường của terminal. Không lưu API key vào Git. Các ID xác định collection và folder **Đơn vị hành chính** cần cập nhật.

```powershell
bun run postman:sync
bun run postman:watch
```

`postman:sync` chạy một lần; `postman:watch` đồng bộ ngay khi khởi động rồi theo dõi thay đổi của `docs/api/openapi.yaml` cho đến khi nhấn `Ctrl+C`. Chỉ dùng một tiến trình đồng bộ cho cùng folder. Thêm endpoint vào OpenAPI với tag `Administrative units` và `summary` tiếng Việt. Script chỉ thêm request còn thiếu theo phương thức và mẫu đường dẫn; không ghi đè hoặc xóa request đã lưu.

## Nạp và xuất dữ liệu

Chạy các lệnh từ thư mục gốc, sau migrations, với `DATABASE_URL` của PostgreSQL đích. CLI dùng tệp cục bộ và PostgreSQL, không tải dữ liệu từ website nguồn. Nạp và công bố dữ liệu cần kết nối trực tiếp có quyền ghi; xuất dữ liệu chỉ cần quyền đọc và quyền ghi tệp. API không chạy migration hoặc import khi khởi động.

| Tệp | Vai trò |
|---|---|
| `data/manifest.json`, `data/provinces.json`, `data/wards.json` | Nguồn nạp snapshot v2, định dạng VietGeo **5**: 34 đơn vị cấp tỉnh và 3.321 đơn vị cấp xã. Manifest ghi ngày dựng `2026-11-02`, mốc bao phủ văn bản `2026-09-20`, số dòng và kích thước tệp. |
| `data/v1/{provinces,districts,wards}.json` | Đầu vào và đầu ra v1. Mỗi tệp là mảng `{level,code,name,full_name,type,parent_code}`. Mã huyện chính thức có **3 chữ số**; cấp tỉnh và cấp xã dùng 2 và 5 chữ số. |
| `data/v2/{provinces,wards,manifest}.json` | Đầu ra của snapshot v2 active trong PostgreSQL, không dùng làm nguồn cho `import_dataset`. Hai mảng chứa đơn vị kèm `profile` như chi tiết v2, không lặp `dataset_version` trên từng dòng. Manifest chứa `dataset_version`, `built_on`, `law_coverage_through` và `counts: {provinces, wards}`. |

### Nạp danh mục v1

```sh
cargo run --locked --bin catalog_data -- import-v1 data/v1
```

Hoặc chạy `bun run dataset:import-v1`. Lệnh thay toàn bộ danh mục ba cấp v1 trong một giao dịch PostgreSQL, không thay đổi snapshot active của v2. Muốn nạp lại cả v1 + v2 trong một lệnh (kèm migrations), dùng `bun run dataset:import-all`.

### Công bố snapshot v2

Với DB mới, sau khi chạy `plan` thành công, dùng `--expect-active none` để công bố snapshot đầu tiên:

```sh
cargo run --locked --bin import_dataset -- plan --data data --version vietgeo-2026-11-02-v5
cargo run --locked --bin import_dataset -- apply --data data --version vietgeo-2026-11-02-v5 --expect-active none --expect-sha256 SHA256_TU_PLAN
```

Thay `SHA256_TU_PLAN` bằng `sha256` trong preview. `plan` chỉ đọc; kiểm tra `counts`, `unit_diffs` và `warnings`. Khi công bố trên DB đã có snapshot, dùng khóa mới và truyền `base_version` từ preview vào `--expect-active` thay cho `none`. Nếu gặp `source_changed` hoặc `stale_base`, lập preview mới. Nếu mất kết nối quanh commit, chạy lại lệnh để đối chiếu audit; replay bản đã nhập trả `skipped`, không đổi bản active. Trên DB mới, toàn bộ chuỗi trên (kèm migrations và import v1) được gói trong một lệnh `bun run dataset:import-all` — script tự plan, đọc `sha256`/`base_version` rồi apply; DB trống thì `base_version` tự là `none`.

Khi nâng cấp DB hiện có, migration giữ đơn vị hiện hành, hồ sơ và registry snapshot. Không cần công bố lại để v2 đọc bản đang active. Migration từ chối xóa các bảng sự kiện thay đổi nếu chúng có bản ghi; nếu gặp lỗi `administrative change history is not empty`, lưu trữ và dọn các bản ghi đó trước khi chạy lại.

Nếu muốn công bố nguồn định dạng 5, không ghi đè khóa hoặc checksum của snapshot đã công bố. So sánh trong `plan` chỉ xét đơn vị hiện hành; `absent` chỉ có nghĩa là không thấy trong bản đích, không đồng nghĩa hết hiệu lực. `built_on` và `law_coverage_through` không phải ngày hiệu lực. `source_citation` giữ trích dẫn từ nguồn; khi nạp, `--effective-on` và `--effective-source` là cặp tùy chọn ghi riêng ngày và URL bằng chứng.

Không sửa byte của migration đã phát hành. Nếu checksum lệch, khôi phục đúng artifact cũ rồi tạo migration mới. Kiểm tra `_sqlx_migrations` trước khi chạy lại một migration chưa xác nhận commit.

### Xuất danh mục từ PostgreSQL

Khi đã nạp cả hai danh mục, chạy `bun run dataset:export` hoặc:

```sh
cargo run --locked --bin catalog_data -- export data
```

Lệnh xuất v1 vào `data/v1/` và xuất snapshot v2 đang active vào `data/v2/`. Lệnh ghi lại các tệp JSON đầu ra nhưng không công bố snapshot và không thay thế ba tệp nguồn v2 ở gốc `data/`.

## Endpoint

Tất cả đều là `GET`. Xem hợp đồng [v1](docs/api/v1.md), [v2](docs/api/v2.md) hoặc [OpenAPI](docs/api/openapi.yaml) để biết bộ lọc, schema và lỗi.

| Tài nguyên | V1 trước 01/07/2025 | V2 từ 01/07/2025 |
|---|---|---|
| Toàn bộ cây | `/api/v1/` | `/api/v2/` |
| Danh sách cấp tỉnh | `/api/v1/p/` | `/api/v2/p/` |
| Chi tiết cấp tỉnh | `/api/v1/p/{code}` | `/api/v2/p/{code}` |
| Danh sách cấp huyện | `/api/v1/d/` | — |
| Chi tiết cấp huyện | `/api/v1/d/{code}` | — |
| Danh sách cấp xã | `/api/v1/w/` | `/api/v2/w/` |
| Chi tiết cấp xã | `/api/v1/w/{code}` | `/api/v2/w/{code}` |

Danh sách không phân trang. V2 trả `data.dataset_version` là snapshot đã đọc; không nhận tham số chọn snapshot. Các đường dẫn dùng chung: `/` (phản hồi tương thích), `/health` (liveness), `/ready` (readiness cho cả hai danh mục), `/docs` và `/openapi.yaml`.

## Cấu hình và vận hành

- **Log:** terminal `stderr` và `logs/vietgeo-api`; `LOG_LEVEL=trace|debug|info|warn|error`. Access logs có target `vietgeo_api::access`; PowerShell: `Get-Content logs/vietgeo-api -Wait | Select-String 'vietgeo_api::access'`. Tra lỗi theo `X-Request-ID`. Rotation theo `LOG_MAX_SIZE_MB` (mặc định 10 MiB, giữ nguyên dòng cắt ngưỡng), lưu `LOG_MAX_FILES` file tính cả file active; archive có đuôi thời gian. Mỗi process dùng thư mục log riêng. `Ctrl+C`/Unix `SIGTERM` dừng nhận request, drain và flush log.
- **Cache:** xem cấu hình Redis trong [`.env.example`](.env.example). TTL mặc định: chi tiết đơn vị v2 và danh sách cấp tỉnh (khi không search) `REDIS_UNIT_TTL_SECONDS=3600`, danh sách cấp xã `REDIS_LIST_TTL_SECONDS=1800`, search theo mã `REDIS_LOOKUP_TTL_SECONDS=300` (giây); search theo tên không cache, các endpoint v1 đọc thẳng PostgreSQL. `ACTIVE_SNAPSHOT_TTL_MS=0` mặc định tra bản v2 active từ PostgreSQL mỗi lần; thử `250` nếu đường đọc tải cao và chấp nhận chậm thấy publish tối đa khoảng 250 ms. Thiết lập này không ảnh hưởng `/ready`. Redis lỗi: xem WARN; API tự dùng PostgreSQL và thử kết nối lại khi có request sau cooldown. Dùng `REDIS_KEY_PREFIX` riêng khi nhiều môi trường dùng chung Redis. Không dùng `FLUSHDB` để invalidation.
- **PostgreSQL:** giới hạn pool, startup connect và acquire timeout cấu hình riêng. Nếu không kết nối được lúc start, API thoát; kiểm tra service, host/port, role, `DATABASE_URL`. Lỗi `FATAL: password authentication failed for user "..."` nghĩa là server đã kết nối được nhưng mật khẩu trong `DATABASE_URL` không khớp mật khẩu thật của role: sửa mật khẩu trong `.env` cho khớp, hoặc đặt lại bằng `ALTER USER <role> PASSWORD '<mật-khẩu-mới>';` rồi cập nhật `.env` tương ứng; kiểm tra nhanh bằng `psql -h <host> -U <role> -d <database> -c 'SELECT 1'`. Nếu DB mất trong khi chạy, `/health` vẫn trả 200 và `/ready` trả 503. `/ready` cũng trả 503 nếu thiếu danh mục v1 hoặc snapshot v2 active. API không coi cache là nguồn thay thế DB.
- **Rate limit:** `RATE_LIMIT_REQUESTS_PER_SECOND=10`, `RATE_LIMIT_BURST_SIZE=20`; một bucket mỗi IP trên mỗi instance. `/health` và `/ready` không tính quota; reverse proxy nên giới hạn quyền gọi `/ready` nếu không cần công khai. Nhiều instance: áp dụng ngân sách toàn cụm tại gateway. `TRUSTED_PROXY_CIDRS` mặc định rỗng; chỉ cấu hình các proxy do mình kiểm soát. Proxy ở biên phải loại bỏ XFF do client gửi và thiết lập IP đã xác thực; proxy nội bộ có thể nối thêm hop của mình. API không tin `CF-Connecting-IP` trực tiếp.
- **HTTP:** `HTTP_MAX_IN_FLIGHT` giới hạn số request đang xử lý mỗi instance (mặc định 128). Hết slot trả ngay `503 SERVER_BUSY` và `Retry-After: 1`, không xếp hàng. `/health` bỏ qua giới hạn này; `/ready` có một slot riêng. `HTTP_REQUEST_TIMEOUT_MS` và `HTTP_MAX_BODY_BYTES` giới hạn xử lý và body. `CORS_ALLOWED_ORIGINS` chỉ nhận danh sách origin HTTP(S) chính xác, không wildcard/credential. Access log không ghi raw query, body hoặc header bí mật.

### Trước khi mở public

Chạy binary release sau ingress có TLS, giới hạn kết nối, thời gian đọc header/body và rate limit toàn cụm. Giữ PostgreSQL và Redis ở mạng riêng. Với nhiều replica API, giữ tổng `số replica × DATABASE_MAX_CONNECTIONS` dưới ngân sách kết nối DB sau khi trừ phần dành cho publish và quản trị.

Đo p95/p99, tỷ lệ `429`/`503`/`504`, thời gian chờ pool và tải PostgreSQL với hỗn hợp tra cứu mã, tìm theo tên và tải cây. Đo cả cache lạnh, cache nóng và khi Redis không sẵn sàng. Không tăng giới hạn đồng thời chỉ để giảm `503` nếu p99 và thời gian chờ pool đang tăng. Nếu I/O log kéo dài latency, tắt `ACCESS_LOG_ENABLED` tại origin khi ingress đã có access log và phép đo theo route.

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

`src/api/` router và endpoint danh mục; `src/server.rs` vòng đời server; `src/middleware/` chính sách HTTP; `src/cache/` Redis; `src/logging.rs` logging; `src/config/` và `src/database/` cấu hình/pool; `src/response/` envelope và validation; `src/bin/` CLI; `migrations/` schema; `data/` nguồn và bản xuất danh mục; `scripts/` script Bun (đọc API, import toàn bộ `import-all`, đồng bộ Postman); `tests/` acceptance. Xem [kiến trúc vận hành](docs/architecture/api.md).

## Giấy phép dữ liệu

### V2 — Địa Chỉ Việt (CC BY 4.0)

Nguồn hiện hành không đổi: [Dữ liệu mở đơn vị hành chính Việt Nam – Địa Chỉ Việt](https://diachiviet.com/du-lieu-mo/), [bản phân phối](https://github.com/HuyChuong/vietnam-administrative-units). Phần tổng hợp, chuẩn hóa và đối chiếu của Địa Chỉ Việt được cấp phép [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). VietGeo chuẩn hóa cấu trúc tệp và tên trường, bỏ URL trang tra cứu và metadata không phục vụ nghiệp vụ, rồi nhập dữ liệu hành chính vào PostgreSQL. Việc ghi nhận nguồn không ngụ ý nhà cung cấp chứng thực VietGeo.

Văn bản quy phạm pháp luật và văn bản hành chính không thuộc đối tượng bảo hộ quyền tác giả (Điều 15 Luật Sở hữu trí tuệ).

