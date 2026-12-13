# VietGeo API

REST API chỉ đọc danh mục đơn vị hành chính Việt Nam: **v1** cho mô hình tỉnh → huyện → xã trước 01/07/2025; **v2** cho mô hình tỉnh → xã từ 01/07/2025. Stack: Rust, Tokio, Axum, SQLx, PostgreSQL và `tracing`. Nguồn và điều khoản: [Giấy phép dữ liệu](#giấy-phép-dữ-liệu).

## Chạy trên máy phát triển

1. Cài Rust stable (edition 2024; dự án kiểm tra trên Rust 1.100) và PostgreSQL 16+. Windows dùng Rust MSVC với Visual Studio Build Tools. `cargo fetch --locked` tải dependency đã khóa. Bun là tùy chọn để chạy các lệnh tắt.
2. Chạy PostgreSQL, tạo database `vietgeo` và role truy cập. Local mới có thể dùng các lệnh `psql` sau với tài khoản quản trị:
   ```sql
   CREATE ROLE vietgeo LOGIN;
   \password vietgeo
   CREATE DATABASE vietgeo OWNER vietgeo;
   ```
   Không chạy lại câu tạo role/database nếu đã có. Production tách role sở hữu schema, importer có quyền ghi và API chỉ đọc. Dùng kết nối riêng, TLS `sslmode=verify-full` theo CA của DB.
3. Sao chép [`.env.example`](.env.example) sang `.env` nếu cần và điền `DATABASE_URL` với URL-encoding cho các ký tự đặc biệt trong mật khẩu. API chỉ đọc `.env` ở thư mục chạy hiện tại. Biến tiến trình ghi đè `.env`; production có thể cấp biến qua môi trường mà không cần file. Không lưu secret trong Git.
4. Chạy migrations với kết nối PostgreSQL trực tiếp, không qua transaction pooling. Nếu nâng cấp production từ schema cũ, xem [quy trình nâng cấp PostgreSQL](#nâng-cấp-postgresql) trước khi chạy.
   ```sh
   cargo run --locked --bin migrate_database -- migrations
   ```
5. Với DB mới, nạp cả v1 và v2 theo [Nạp và xuất dữ liệu](#nạp-và-xuất-dữ-liệu). Có thể gộp bước 4 và bước nạp bằng `bun run dataset:import-all`. Sau đó chạy:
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
| Nạp danh mục v2 | `bun run dataset:import-v2` | `cargo run --locked --bin catalog_data -- import-v2 data/v2` |
| Chạy migrations rồi nạp v1 và v2 | `bun run dataset:import-all` | `bun scripts/import-all.js` (migrate → import-v1 → import-v2) |
| Xuất JSON hai danh mục | `bun run dataset:export ./exported-catalogs` | `cargo run --locked --bin catalog_data -- export ./exported-catalogs` |
| Kiểm tra code sau khi sửa | `bun run check` | `cargo check --locked --all-targets` |
| Chạy test | `bun run test` | `cargo test --locked` |
| Cập nhật schema khi có migration mới | `bun run migrate` | `cargo run --locked --bin migrate_database -- migrations` |

`bun run dataset:import-all --data <dir>` dùng thư mục chứa `v1/` và `v2/` thay cho `data/`. Thêm `--dry-run` để chỉ in lệnh hoặc `--skip-migrate` nếu DB đích đã có schema hiện hành. `bunfig.toml` tắt tự động nạp `.env` của Bun để các script dùng đúng cơ chế cấu hình của VietGeo như khi chạy Cargo trực tiếp.

### Đồng bộ Postman local

Cấp `POSTMAN_API_KEY`, `POSTMAN_COLLECTION_ID` và `POSTMAN_FOLDER_ID` qua biến môi trường của terminal. Không lưu API key vào Git. Các ID xác định collection và folder **Đơn vị hành chính** cần cập nhật.

```powershell
bun run postman:sync --dry-run
bun run postman:sync
bun run postman:watch
```

`postman:sync --dry-run` liệt kê các endpoint trong OpenAPI mà không đọc thông tin kết nối Postman hay gửi request; không so sánh với collection từ xa. `postman:sync` chạy một lần; `postman:watch` đồng bộ ngay khi khởi động rồi theo dõi thay đổi của `docs/api/openapi.yaml` cho đến khi nhấn `Ctrl+C`. Chỉ dùng một tiến trình đồng bộ cho cùng folder. Thêm endpoint vào OpenAPI với tag `Administrative units` và `summary` tiếng Việt. Script chỉ thêm request còn thiếu theo phương thức và mẫu đường dẫn; không ghi đè hoặc xóa request đã lưu.

## Nạp và xuất dữ liệu

Chạy các lệnh từ thư mục gốc, sau migrations, với `DATABASE_URL` của PostgreSQL đích. CLI chỉ dùng tệp cục bộ và PostgreSQL; không tải dữ liệu từ website nguồn. Lệnh nạp cần kết nối PostgreSQL trực tiếp có quyền ghi; lệnh xuất cần quyền đọc DB và quyền ghi tệp. API không chạy migration hoặc import khi khởi động.

| Tệp nguồn và tệp xuất | Trường trong mỗi phần tử của mảng JSON |
|---|---|
| `data/v1/{provinces,districts,wards}.json` | `level`, `code`, `name`, `full_name`, `type`, `parent_code` |
| `data/v2/provinces.json` | `code`, `name`, `full_name`, `type`, `reported_ward_count` |
| `data/v2/wards.json` | `code`, `name`, `full_name`, `type`, `parent_code`, `postal_code`, `area_km2`, `reported_population`, `source_citation` |

Không có tệp danh mục ở gốc `data/`. Mã tỉnh, huyện và xã là chuỗi có lần lượt 2, 3 và 5 chữ số; giữ số `0` đầu. `name` không có danh xưng, còn `full_name` có danh xưng. `type` dùng các khóa loại như trong [v1](docs/api/v1.md#đơn-vị-và-bộ-lọc) và [v2](docs/api/v2.md#bộ-lọc), không dùng danh xưng tiếng Việt. Ở v2, `area_km2` là số JSON, `reported_population` là số nguyên hoặc `null` nếu nguồn không cung cấp, và `source_citation` giữ trích dẫn theo nguồn. `reported_ward_count` là số đơn vị cấp xã theo nguồn, không phải số đếm lại từ API.

Xem [báo cáo kiểm toán dữ liệu](docs/data-audit.md) để biết nguồn v2, giấy phép, ngày dựng, mốc bao phủ văn bản và kết quả đối chiếu.

### Nạp danh mục

```sh
cargo run --locked --bin catalog_data -- import-v1 data/v1
cargo run --locked --bin catalog_data -- import-v2 data/v2
```

Có thể dùng `bun run dataset:import-v1` và `bun run dataset:import-v2`. Mỗi lệnh thay toàn bộ danh mục tương ứng trong một giao dịch PostgreSQL; không đổi danh mục còn lại. Các mảng đầu vào phải có dữ liệu; với v2, `reported_ward_count` phải khớp số dòng xã thuộc từng tỉnh. Nếu nạp thất bại, DB giữ danh mục đã commit trước đó. API đọc dữ liệu mới sau khi giao dịch commit, không cần khởi động lại. `bun run dataset:import-all` chạy migrations, nạp v1 rồi nạp v2; đây không phải một giao dịch chung cho cả ba bước.

### Xuất danh mục từ PostgreSQL

Cần nạp đủ hai danh mục trước khi xuất. Chọn một đường dẫn đích **chưa tồn tại**:

```sh
cargo run --locked --bin catalog_data -- export ./exported-catalogs
```

Lệnh đọc cùng một snapshot PostgreSQL, kiểm tra danh mục và số xã báo cáo, rồi chuẩn bị đủ năm tệp JSON (sắp theo mã) ở thư mục tạm cạnh đích trước khi công bố bằng một thao tác đổi tên. Không ghi đè `data/` hay bộ đã công bố, không xuất manifest và không thay đổi DB. Chỉ đưa bộ mới vào quy trình tiêu thụ sau khi lệnh trả thành công. Chọn tên đích mới trong thư mục do bên xuất quản lý; không tạo đường dẫn đó song song từ công cụ khác. Thiếu cấu hình DB làm CLI trả lỗi exit `1` thay vì panic.

### Nâng cấp PostgreSQL

Migration 0006 giữ nguyên danh mục v1 và giữ dữ liệu hiện hành v2 cùng hồ sơ đi kèm, đồng thời chuẩn hóa tên v2. Sau khi commit, các snapshot v2 không hoạt động, các bản ghi đăng ký/audit của cơ chế snapshot cũ và cột URL nguồn tùy chọn cũ `administrative_units.source_url` không còn trong DB live. Trích dẫn văn bản của dữ liệu hiện hành vẫn được giữ. Muốn tra cứu hoặc khôi phục dữ liệu đã bỏ, phải giữ bản sao lưu DB trước migration; JSON xuất từ CLI không thay thế bản sao lưu.

Migration `0007` đổi tên bảng để phân biệt v1/v2; `0008` cho hai danh mục dùng chung `unit_types`; `0009` đồng nhất cột và chuyển liên kết cha v1 từ `parent_code` sang `parent_id`, giữ nguyên quan hệ hiện có. Xem [schema hiện hành](docs/architecture/api.md#hai-danh-mục-postgresql). Không cần nạp lại dữ liệu. Cập nhật các truy vấn SQL bên ngoài ứng dụng dùng tên bảng/cột cũ, và dùng binary mới sau khi chạy migration.

1. Lên lịch cửa sổ bảo trì. Ngừng tiến trình import và mọi ghi khác vào DB; rút lưu lượng và dừng API cũ trước khi áp dụng schema mới. Dùng công cụ PostgreSQL cùng major với máy chủ hoặc bản mới hơn có hỗ trợ máy chủ đó. Chuẩn bị kết nối trực tiếp có quyền đọc toàn bộ DB để sao lưu, và kết nối có quyền DDL để chạy migration.
2. Sao lưu toàn bộ database production bằng `pg_dump` định dạng custom rồi kiểm tra mục lục với `pg_restore --list`. Ví dụ dưới đây dùng dịch vụ libpq `vietgeo-prod` đã cấu hình trỏ đúng DB đích; cấp mật khẩu qua cơ chế xác thực đã cấu hình, không ghi vào lệnh. Dùng tên tệp mới và giữ bản sao ở nơi hạn chế truy cập.
   ```sh
   pg_dump --dbname="service=vietgeo-prod" --format=custom --file="vietgeo-pre-upgrade.dump"
   pg_restore --list "vietgeo-pre-upgrade.dump"
   ```
   Chỉ tiếp tục khi cả hai lệnh thành công và mục lục chứa schema và dữ liệu cần giữ, gồm registry/audit cũ nếu nâng cấp từ trước `0006`. `--list` không kiểm chứng khả năng khôi phục dữ liệu; diễn tập khôi phục vào một DB riêng trước khi nâng cấp production.
3. Với `DATABASE_URL` trỏ đúng DB đã sao lưu, chạy runner sau. Các migration đã phát hành phải giữ nguyên từng byte để khớp checksum SQLx. Nếu checksum lệch, khôi phục đúng artifact cũ, không sửa bản ghi theo dõi hoặc sửa migration đã áp dụng.
   ```sh
   cargo run --locked --bin migrate_database -- migrations
   ```
   Nếu migration 0006 trả `SQLSTATE 23514`, kiểm tra dữ liệu cũ trước khi thử lại: có thể không xác định được danh mục v2 hiện hành, danh mục được chọn không có đơn vị cấp xã, tên cấp xã không có tiền tố hợp lệ, hoặc hồ sơ đi kèm thiếu hay không khớp. Nếu nâng cấp từ trước 0005 và migration 0005 từ chối vì còn lịch sử thay đổi hành chính, lưu trữ riêng và xử lý rõ ràng các bản ghi đó trước khi chạy lại.
4. Xác nhận migration `0009` trong `_sqlx_migrations`, khởi động binary API mới và kiểm tra `/ready` cùng các yêu cầu đại diện cho v1 và v2 trước khi mở lại lưu lượng. Không cần nạp lại hai danh mục chỉ vì nâng cấp nếu trước đó cả hai đã có dữ liệu. Nếu kết nối mất quanh commit, kiểm tra `_sqlx_migrations` trước khi chạy lại. Nếu cần quay về schema cũ sau commit, khôi phục bản sao lưu vào DB riêng, xác minh rồi mới chuyển lưu lượng về binary cũ và DB đã khôi phục.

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

Tất cả endpoint v1/v2 trả mảng JSON trực tiếp khi thành công, không phân trang. Tra cứu theo mã trả mảng có đúng một phần tử; mã không tồn tại vẫn trả `404`. Đơn vị chỉ có `code`, `name`, `full_name`; nhánh cây có thêm mảng con tương ứng. Các đường dẫn dùng chung: `/` (phản hồi tương thích, `data: "VietGeo Api"`), `/health` (liveness), `/ready` (readiness cho cả hai danh mục), `/docs` và `/openapi.yaml`.

## Cấu hình và vận hành

- **Log:** terminal `stderr` và `logs/vietgeo-api`; `LOG_LEVEL=trace|debug|info|warn|error`. Access logs có target `vietgeo_api::access`; PowerShell: `Get-Content logs/vietgeo-api -Wait | Select-String 'vietgeo_api::access'`. Tra lỗi theo `X-Request-ID`. Rotation theo `LOG_MAX_SIZE_MB` (mặc định 10 MiB, giữ nguyên dòng cắt ngưỡng), lưu `LOG_MAX_FILES` file tính cả file active; archive có đuôi thời gian. Mỗi process dùng thư mục log riêng. `Ctrl+C`/Unix `SIGTERM` dừng nhận request, drain và flush log.
- **PostgreSQL:** là nguồn dữ liệu của mọi endpoint danh mục. Giới hạn pool, timeout kết nối lúc khởi động và timeout lấy kết nối từ pool được cấu hình riêng. Nếu không kết nối được lúc khởi động, API thoát; kiểm tra service, host/port, role và `DATABASE_URL`. Với lỗi `FATAL: password authentication failed for user "..."`, kiểm tra mật khẩu và URL-encoding trong `DATABASE_URL`; thử kết nối bằng `psql -h <host> -U <role> -d <database> -c 'SELECT 1'`. Nếu DB mất trong khi chạy, `/health` vẫn trả `200` và `/ready` trả `503 NOT_READY`. `/ready` cũng trả `503 NOT_READY` nếu chưa có dữ liệu v1 hoặc v2.
- **Cache danh mục:** bốn GET lớn (cây và danh sách xã/phường mặc định của mỗi phiên bản) tái sử dụng JSON trong tiến trình, nhưng luôn kiểm tra thế hệ dữ liệu với PostgreSQL trước. `CATALOG_CACHE_TTL_SECONDS=300`; dùng `0` để tắt. Chỉ thay danh mục qua importer nếu đang bật cache; xem [kiến trúc cache](docs/architecture/api.md#đường-đọc-và-hiệu-năng) khi cập nhật SQL trực tiếp hoặc phục hồi DB.
- **Rate limit:** `RATE_LIMIT_REQUESTS_PER_SECOND=10`, `RATE_LIMIT_BURST_SIZE=20`; một bucket mỗi IP trên mỗi instance. `/health` và `/ready` không tính quota; reverse proxy nên giới hạn quyền gọi `/ready` nếu không cần công khai. Nhiều instance: áp dụng ngân sách toàn cụm tại gateway. `TRUSTED_PROXY_CIDRS` mặc định rỗng; chỉ cấu hình các proxy do mình kiểm soát. Proxy ở biên phải loại bỏ XFF do client gửi và thiết lập IP đã xác thực; proxy nội bộ có thể nối thêm hop của mình. API không tin `CF-Connecting-IP` trực tiếp.
- **HTTP:** `HTTP_MAX_IN_FLIGHT` giới hạn số request đang xử lý mỗi instance (mặc định 128). Hết slot trả ngay `503 SERVER_BUSY` và `Retry-After: 1`, không xếp hàng. `/health` bỏ qua giới hạn này; `/ready` có một slot riêng. `HTTP_REQUEST_TIMEOUT_MS` và `HTTP_MAX_BODY_BYTES` giới hạn xử lý và body. `CORS_ALLOWED_ORIGINS` chỉ nhận danh sách origin HTTP(S) chính xác, không wildcard/credential. Access log không ghi raw query, body hoặc header bí mật.

### Xem thống kê cache RAM

Không dùng Redis Insight. Đọc mục `cache` của file giám sát (đường dẫn dưới đây dùng `LOG_DIRECTORY=logs` mặc định):

```powershell
(Get-Content .\logs\vietgeo-log-health.json -Raw | ConvertFrom-Json).cache | ConvertTo-Json -Depth 3
```

Có tổng `hits`, `misses`, `hit_rate_percent` và thống kê theo `v1_tree`, `v1_wards`, `v2_tree`, `v2_wards`. File cập nhật khoảng một giây khi counter đổi; số liệu reset theo process khi restart. Tỷ lệ là `null` nếu chưa có lượt tra cache. Request đi thẳng DB hoặc cache bị tắt không tính vào tỷ lệ. Miss vẫn tính khi tải dữ liệu thất bại; xem [quy tắc đếm](docs/architecture/api.md#đường-đọc-và-hiệu-năng).

### Trước khi mở public

Dùng [mẫu Nginx](deploy/nginx.conf) làm file cấu hình riêng cho một API loopback. Thay `server_name`, cổng upstream và đường dẫn chứng chỉ thật. Tạo `logs/` tại prefix của Nginx (Windows tạo cả `temp/` và dùng đường dẫn canonical); kiểm tra bằng `nginx -t -p /đường/dẫn/prefix/ -c /đường/dẫn/nginx.conf` trước khi nạp. Chỉ Nginx được công khai; đặt `TRUSTED_PROXY_CIDRS=127.0.0.1/32` nếu Nginx cùng host và kết nối origin bằng IPv4 loopback. Mẫu đặt lại `X-Forwarded-For`; nếu có thêm load balancer, xác định chuỗi proxy tin cậy trước khi áp quota theo IP.

Mẫu có TLS 1.2/1.3, 32 request đồng thời mỗi IP sau khi đọc đủ header, 512 request mỗi dịch vụ và tối đa 2.048 socket mỗi worker (gồm cả upstream). Header: 5 s; body: 5 s giữa lần đọc; gửi response: 10 s giữa lần ghi; proxy read: 15 s giữa lần đọc upstream. Đây không phải deadline tuyệt đối cho toàn bộ body/response. Các phản hồi transport từ ingress không phải error envelope của API; lỗi do API sinh được chuyển nguyên trạng. Access log ingress không ghi URL/query/header credentials. Hạn chế quyền đọc error log của Nginx vì nó có thể chứa request line khi chẩn đoán kết nối.

Giữ PostgreSQL ở mạng riêng. Với nhiều replica, giữ tổng `số replica × DATABASE_MAX_CONNECTIONS` dưới ngân sách kết nối DB sau khi trừ phần dành cho nhập dữ liệu và quản trị. Giữ rate limit ứng dụng; chỉ thêm quota toàn cụm khi đã chọn nơi áp quota và xác minh IP thật.

Đo p95/p99, tỷ lệ `429`/`503`/`504`, acquire pool và tải PostgreSQL với hỗn hợp tra mã, tìm tên và tải cây. Không tăng đồng thời chỉ để giảm `503` nếu p99/acquire đang tăng. Cảnh báo khi `logs/vietgeo-log-health.json` không cập nhật quá 20 s, `queue_full`, `io_errors` hoặc `lost` tăng. `queue_full` nghĩa là producer đã phải chờ, **không** có nghĩa mất log. Chỉ số riêng cho mỗi sink và reset theo PID. Giữ ngân sách shutdown hữu hạn ở supervisor; khi sink treo hoặc process bị kill không thể bảo đảm flush. Chỉ tắt access log ở origin khi đã quyết định ingress có đủ dữ kiện thay thế.

Xem [báo cáo rehearsal production readiness](docs/production-readiness.md) để biết số đo, ca client chậm, danh sách tệp thay đổi và giới hạn chưa kiểm chứng. Probe loopback có giới hạn, chỉ chạy trên staging với CA test: `python scripts/verify-ingress.py --case header --port <cổng-TLS> --ca <cert.pem> --timeout 5` (đổi `header` thành `body` cho kiểm tra body). Ca `receive` cần origin fixture đủ lớn và đối chiếu thời gian/byte trong access log, không dùng để thử trên production.

## Kiểm tra

```sh
cargo fmt --check
cargo check --locked --all-targets
cargo clippy --locked --all-targets
cargo test --locked
```

Acceptance test PostgreSQL dùng **database mới, riêng biệt**, tên `vietgeo_verify`, trên một IP loopback tường minh. Tạo thư mục tạm bên ngoài repo, cấu hình `VIETGEO_TEST_DATABASE_URL` và `VIETGEO_TEST_SCRATCH`. Không dùng database project. Chạy:

```sh
cargo test --locked --test postgres_dataset -- --ignored --test-threads=1 --nocapture
```

## Cấu trúc

`src/api/` router và endpoint danh mục; `src/server.rs` vòng đời server; `src/middleware/` chính sách HTTP; `src/logging.rs` logging; `src/config/` và `src/database/` cấu hình/pool; `src/response/` envelope và validation; `src/bin/` CLI; `migrations/` schema; `data/` nguồn và bản xuất danh mục; `scripts/` script Bun (đọc API, nạp cả hai danh mục, đồng bộ Postman); `tests/` acceptance. Xem [kiến trúc vận hành](docs/architecture/api.md).

## Giấy phép dữ liệu

### V2 — Địa Chỉ Việt (CC BY 4.0)

Nguồn hiện hành không đổi: [Dữ liệu mở đơn vị hành chính Việt Nam – Địa Chỉ Việt](https://diachiviet.com/du-lieu-mo/), [bản phân phối](https://github.com/HuyChuong/vietnam-administrative-units). Phần tổng hợp, chuẩn hóa và đối chiếu của Địa Chỉ Việt được cấp phép [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). VietGeo chuẩn hóa cấu trúc tệp và tên trường, bỏ URL trang tra cứu và metadata không phục vụ nghiệp vụ, rồi nhập dữ liệu hành chính vào PostgreSQL. Việc ghi nhận nguồn không ngụ ý nhà cung cấp chứng thực VietGeo.

Văn bản quy phạm pháp luật và văn bản hành chính không thuộc đối tượng bảo hộ quyền tác giả (Điều 15 Luật Sở hữu trí tuệ).

