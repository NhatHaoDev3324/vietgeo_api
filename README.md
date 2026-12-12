# VietGeo API

REST API đọc dữ liệu đơn vị hành chính Việt Nam: tra cứu tỉnh/xã, quan hệ trực thuộc, ánh xạ cũ–mới và so sánh snapshot đã công bố. Stack: Rust, Tokio, Axum, SQLx, PostgreSQL, Redis và `tracing`. Nguồn và điều khoản: [Giấy phép dữ liệu](#giấy-phép-dữ-liệu).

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
6. Import hoặc kiểm tra snapshot hiện có theo hướng dẫn dưới đây, rồi chạy:
   ```sh
   cargo run --locked --bin vietgeo_api
   ```
   Mặc định API nghe tại `http://127.0.0.1:3000`: [Swagger UI](http://127.0.0.1:3000/docs), [liveness](http://127.0.0.1:3000/health), [readiness](http://127.0.0.1:3000/ready). Windows nếu linker không ghi được vào `target`, trong PowerShell đặt `$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'VietGeo\cargo-target'` trước lệnh Cargo.

### Lệnh tắt với Bun

Nếu đã cài Bun, chạy từ thư mục gốc dự án. Không cần `bun install`. Hai lệnh đọc API dùng địa chỉ local mặc định `127.0.0.1:3000`.

| Khi nào dùng | Lệnh Bun | Lệnh trực tiếp |
|---|---|---|
| Bật API local | `bun run dev` | `cargo run --locked --bin vietgeo_api` |
| Chạy API bản tối ưu | `bun run start` | `cargo run --locked --release --bin vietgeo_api` |
| Kiểm tra API đã sẵn sàng | `bun run ready` | `Invoke-RestMethod http://127.0.0.1:3000/ready` |
| Xem bản dữ liệu đang active | `bun run dataset:current` | `Invoke-RestMethod http://127.0.0.1:3000/api/v1/datasets/current` |
| Kiểm tra code sau khi sửa | `bun run check` | `cargo check --locked --all-targets` |
| Chạy test | `bun run test` | `cargo test --locked` |
| Cập nhật schema khi có migration mới | `bun run migrate` | `cargo run --locked --bin migrate_database -- migrations` |

```powershell
bun run dataset:plan --version vietgeo-2026-11-02
bun run dataset:apply --version vietgeo-2026-11-02 --expect-active BASE_VERSION --expect-sha256 SHA256_TU_PLAN
```

Thay các giá trị giữ chỗ bằng kết quả preview theo phần bên dưới. `bunfig.toml` tắt tự động nạp `.env` của Bun để các script dùng đúng cơ chế cấu hình của VietGeo như khi chạy Cargo trực tiếp.

### Đồng bộ Postman local

Cấp `POSTMAN_API_KEY`, `POSTMAN_COLLECTION_ID` và `POSTMAN_FOLDER_ID` qua biến môi trường của terminal. Không lưu API key vào Git. Các ID xác định collection và folder **Đơn vị hành chính** cần cập nhật.

```powershell
bun run postman:sync
bun run postman:watch
```

`postman:sync` chạy một lần; `postman:watch` đồng bộ ngay khi khởi động rồi theo dõi thay đổi của `docs/api/openapi.yaml` cho đến khi nhấn `Ctrl+C`. Chỉ dùng một tiến trình đồng bộ cho cùng folder. Thêm endpoint vào OpenAPI với tag `Administrative units` và `summary` tiếng Việt. Script chỉ thêm request còn thiếu theo phương thức và mẫu đường dẫn; không ghi đè hoặc xóa request đã lưu.

## Phát hành dữ liệu

`data/` dùng định dạng VietGeo 4: `manifest.json` ghi phiên bản định dạng, ngày dựng, ngày bao phủ pháp lý, số dòng và kích thước tệp; `provinces.json`, `wards.json` và `mappings.json` chứa các mảng bản ghi. Importer chỉ đọc tệp cục bộ và PostgreSQL, không gọi website nguồn.

```sh
cargo run --locked --bin import_dataset -- plan --data data --version vietgeo-2026-11-02
cargo run --locked --bin import_dataset -- apply --data data --version vietgeo-2026-11-02 --expect-active none --expect-sha256 <hash>
```

Nếu nâng cấp từ bản định dạng 3, chạy migration trước khi import và dùng version key mới như trên. Tệp đã chuẩn hóa có SHA-256 mới; không ghi đè version key hoặc checksum của snapshot đã công bố. Bản cũ vẫn truy cập được theo version.

API không còn trả URL trang tra cứu ở chi tiết đơn vị hoặc `source_repository_url`, `source_url`, `license`, `attribution` ở metadata snapshot. Nguồn và điều khoản sử dụng được ghi trong mục [Giấy phép dữ liệu](#giấy-phép-dữ-liệu). `source_citation` và `effective_source_url` vẫn được giữ vì là trích dẫn và bằng chứng pháp lý.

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

### API v2

| Endpoint GET | Chức năng |
| --- | --- |
| `/api/v2/` | Toàn bộ cây tỉnh/thành phố và các xã/phường/đặc khu trực thuộc |
| `/api/v2/p/` | Danh sách tỉnh/thành phố có phân trang |
| `/api/v2/p/{code}` | Chi tiết tỉnh/thành phố theo mã 2 chữ số |
| `/api/v2/w/` | Danh sách xã/phường/đặc khu có phân trang |
| `/api/v2/w/{code}` | Chi tiết xã/phường/đặc khu theo mã 5 chữ số |

Xem [ví dụ request và response v2](docs/api/v2.md). Các endpoint v1 không đổi.

## Cấu hình và vận hành

- **Log:** terminal `stderr` và `logs/vietgeo-api`; `LOG_LEVEL=trace|debug|info|warn|error`. Access logs có target `vietgeo_api::access`; PowerShell: `Get-Content logs/vietgeo-api -Wait | Select-String 'vietgeo_api::access'`. Tra lỗi theo `X-Request-ID`. Rotation theo `LOG_MAX_SIZE_MB` (mặc định 10 MiB, giữ nguyên dòng cắt ngưỡng), lưu `LOG_MAX_FILES` file tính cả file active; archive có đuôi thời gian. Mỗi process dùng thư mục log riêng. `Ctrl+C`/Unix `SIGTERM` dừng nhận request, drain và flush log.
- **Cache:** các biến `REDIS_*_TTL_SECONDS` trong [`.env.example`](.env.example) tách chi tiết/tỉnh, danh sách, tra cứu mã và metadata. `ACTIVE_SNAPSHOT_TTL_MS=0` mặc định tra bản active từ PostgreSQL mỗi lần; thử `250` nếu đường đọc tải cao và chấp nhận chậm thấy publish tối đa khoảng 250 ms. Thiết lập này chỉ ảnh hưởng lựa chọn bản active, không ảnh hưởng version chỉ định hoặc `/ready`. Redis lỗi: xem WARN; API tự dùng PostgreSQL và thử kết nối lại khi có request sau cooldown. Dùng `REDIS_KEY_PREFIX` riêng khi nhiều môi trường dùng chung Redis. Không dùng `FLUSHDB` để invalidation.
- **PostgreSQL:** giới hạn pool, startup connect và acquire timeout cấu hình riêng. Nếu không kết nối được lúc start, API thoát; kiểm tra service, host/port, role, `DATABASE_URL`. Nếu DB mất trong khi chạy, `/health` vẫn trả 200, `/ready` trả 503; `/ready` cũng trả 503 nếu chưa import bản active. API không coi cache là nguồn thay thế DB.
- **Rate limit:** `RATE_LIMIT_REQUESTS_PER_SECOND=10`, `RATE_LIMIT_BURST_SIZE=20`; một bucket mỗi IP trên mỗi instance. `/health` và `/ready` không tính quota; reverse proxy nên giới hạn quyền gọi `/ready` nếu không cần công khai. Nhiều instance: áp dụng ngân sách toàn cụm tại gateway. `TRUSTED_PROXY_CIDRS` mặc định rỗng; chỉ cấu hình các proxy do mình kiểm soát. Proxy ở biên phải loại bỏ XFF do client gửi và thiết lập IP đã xác thực; proxy nội bộ có thể nối thêm hop của mình. API không tin `CF-Connecting-IP` trực tiếp.
- **HTTP:** `HTTP_MAX_IN_FLIGHT` giới hạn số request đang xử lý mỗi instance (mặc định 128). Hết slot trả ngay `503 SERVER_BUSY` và `Retry-After: 1`, không xếp hàng. `/health` bỏ qua giới hạn này; `/ready` có một slot riêng. `HTTP_REQUEST_TIMEOUT_MS` và `HTTP_MAX_BODY_BYTES` giới hạn xử lý và body. `CORS_ALLOWED_ORIGINS` chỉ nhận danh sách origin HTTP(S) chính xác, không wildcard/credential. Access log không ghi raw query, body hoặc header bí mật.

### Trước khi mở public

Chạy binary release sau ingress có TLS, giới hạn kết nối, thời gian đọc header/body và rate limit toàn cụm. Giữ PostgreSQL và Redis ở mạng riêng. Với nhiều replica API, giữ tổng `số replica × DATABASE_MAX_CONNECTIONS` dưới ngân sách kết nối DB sau khi trừ phần dành cho publish và quản trị.

Đo p95/p99, tỷ lệ `429`/`503`/`504`, thời gian chờ pool và tải PostgreSQL với hỗn hợp tra cứu mã, tìm theo tên, ánh xạ và so sánh snapshot. Đo cả cache lạnh, cache nóng và khi Redis không sẵn sàng. Không tăng giới hạn đồng thời chỉ để giảm `503` nếu p99 và thời gian chờ pool đang tăng. Nếu I/O log kéo dài latency, tắt `ACCESS_LOG_ENABLED` tại origin khi ingress đã có access log và phép đo theo route.

Nếu dùng cache HTTP tại ingress, chỉ cache `200` cho endpoint đọc snapshot được ghim bằng version, giữ đầy đủ path/query trong cache key và tôn trọng `Vary`. Không cache lỗi, probe, hay metadata có cờ `active` bằng policy đó.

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

`src/api/` router, module đơn vị/lịch sử/dataset (handler, DTO, service và repository); `src/server.rs` vòng đời server; `src/middleware/` chính sách HTTP; `src/cache/` Redis; `src/logging.rs` logging; `src/config/` và `src/database/` cấu hình/pool; `src/response/` envelope và validation; `src/bin/` CLI; `migrations/` schema; `data/` dataset VietGeo chuẩn hóa; `tests/` acceptance. Xem [kiến trúc vận hành](docs/architecture/api.md).

## Giấy phép dữ liệu

```text
Giấy phép và ghi nhận nguồn dữ liệu — VietGeo

Dữ liệu mở đơn vị hành chính Việt Nam - Địa Chỉ Việt (diachiviet.com)
https://diachiviet.com/du-lieu-mo/
Bản phân phối: https://github.com/HuyChuong/vietnam-administrative-units

Phần tổng hợp, chuẩn hoá và đối chiếu của Địa Chỉ Việt được cấp phép CC BY 4.0:
https://creativecommons.org/licenses/by/4.0/
VietGeo chuẩn hóa cấu trúc tệp và tên trường, bỏ URL trang tra cứu và metadata không phục vụ nghiệp vụ, rồi nhập dữ liệu hành chính vào PostgreSQL. Việc ghi nhận nguồn không ngụ ý nhà cung cấp chứng thực VietGeo.

Văn bản quy phạm pháp luật và văn bản hành chính không thuộc đối tượng bảo hộ quyền tác giả (Điều 15 Luật Sở hữu trí tuệ).

Bộ dữ liệu có dùng danh mục đơn vị hành chính trước 01/07/2025 từ dự án dưới đây, theo giấy phép MIT:

----------------------------------------------------------------
thanglequoc/vietnamese-provinces-database
https://github.com/thanglequoc/vietnamese-provinces-database

MIT License

Copyright (c) 2021 Thang Le Quoc

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
