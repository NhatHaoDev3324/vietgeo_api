# Kiến trúc và vận hành VietGeo

```mermaid
flowchart LR
    M[HTTP policy] --> H[Router và handler]
    H --> S[Service]
    S --> R[Repository]
    R --> P[(PostgreSQL)]
    I[Migration và importer CLI] --> P
```

`src/main.rs` khởi động runtime; `src/server.rs` lắp cấu hình, logging, pool và HTTP. `src/modules/router.rs` ghép các route theo chức năng. `src/middleware/` xử lý chính sách HTTP dùng chung; `src/response/` giữ hợp đồng lỗi.

## Sửa API ở đâu?

| Việc cần sửa | Vị trí |
|---|---|
| Route v1/v2; tham số và lỗi xác thực danh mục | `modules/catalog/router.rs`, `dto.rs`, `query.rs` |
| Thứ tự xử lý tra cứu, lỗi danh mục rỗng, chọn snapshot hay PostgreSQL | `modules/catalog/service.rs` |
| SQL danh mục, cấu trúc cây và đường dẫn riêng từng phiên bản | `modules/catalog/v1/` và `v2/`: `repository.rs`, `projection.rs`, `dto.rs` |
| Làm mới snapshot, chỉ mục trong RAM, giới hạn cache JSON | `modules/catalog/snapshot/`: `store.rs`, `mod.rs`, `response_cache.rs` |
| Chuyển đổi địa chỉ | `modules/conversion/`; câu SQL chính ở `lookup_addresses.sql` |
| `/`, `/health`, `/ready` | `modules/health/` |
| Swagger UI và OpenAPI | `modules/documentation/`, hợp đồng ở `docs/api/openapi.yaml` |

Tên file và thư mục Rust dùng `snake_case`. `mod.rs` khai báo và giới hạn những gì module công khai; `router.rs` đăng ký phương thức/URL; `handler.rs` đọc HTTP và gọi `service.rs`; `repository.rs` truy vấn PostgreSQL. Dùng `model.rs` cho kiểu nội bộ và `dto.rs` cho dữ liệu trao đổi. Chỉ tạo các lớp một chức năng cần: ví dụ module tài liệu không có service hoặc repository.

Cấu hình ở `src/config/`, kết nối PostgreSQL ở `src/database/`, logging và báo cáo sức khỏe ở `src/logging/`. Bài chạy đầu-cuối `tests/postgres_dataset.rs` điều phối các kịch bản schema, dữ liệu và HTTP trong `tests/postgres_dataset/`.

V1 và v2 dùng chung hợp đồng lỗi trong `src/response/`. `/api/v1` và `/api/v2` trả cây đầy đủ; `/api/v1/p` và `/api/v2/p` trả danh sách tỉnh/thành phố theo mã tăng dần. `/api/v1/d/{code}` tra theo mã hoặc slug tỉnh để lấy danh sách huyện; `/api/v1/w/{code}` tra theo mã hoặc slug huyện để lấy danh sách xã; `/api/v2/w/{code}` tra theo mã hoặc slug tỉnh để lấy danh sách xã v2 (v2 rỗng trả `503`). Trả các đơn vị con theo mã tăng dần, hoặc `[]` nếu không có con và `404` nếu không tìm thấy cha. Đối tượng đơn vị có `code`, `name`, `full_name`, `type`, `slug`; nhánh cây có thêm mảng con. Các endpoint cây và danh sách trả mảng JSON; `/path` trả object chuỗi cha. Không phân trang.

## Hai danh mục PostgreSQL

`public.administrative_units_v1` và `public.administrative_units_v2` có cùng bảy cột nghiệp vụ với JSON: `level`, `code`, `name`, `full_name`, `type`, `parent_code`, `slug`. `(level, code)` là duy nhất trong mỗi bảng. Khóa ngoại `(parent_level, parent_code)` tham chiếu `(level, code)` trong cùng bảng; ở cấp tỉnh cả hai trường cha là `NULL`. `id` là khóa chính tự sinh và `parent_level` được sinh từ `level`; cả hai là cột nội bộ, không xuất ra JSON. PostgreSQL tính và lưu `slug` từ `name`; CLI kiểm tra slug trong tệp nhập theo giá trị được sinh và xuất chính giá trị đã lưu.

| Danh mục | Cấp và độ dài mã | Quan hệ |
|---|---|---|
| V1, trước 01/07/2025 | Tỉnh/huyện/xã: cấp `1/2/3`, mã `2/3/5` chữ số | Tỉnh → huyện → xã |
| V2, từ 01/07/2025 | Tỉnh/xã: cấp `1/2`, mã `2/5` chữ số | Tỉnh → xã |

`public.unit_types` là danh mục loại đơn vị dùng chung, mỗi `key` có một dòng. Cột `type` cùng với `level` tham chiếu `(key, level_v1)` hoặc `(key, level_v2)`. `NULL` nghĩa là loại không dùng ở phiên bản đó. Ví dụ, `ward` ở cấp 3 của v1 và cấp 2 của v2; loại cấp huyện và `township` chỉ có ở v1, `special_zone` chỉ có ở v2.

Các trường v2 bổ sung giữ cùng tên khi xuất JSON từ các bảng chuẩn hóa: `province_details_v2.reported_child_count`; `ward_details_v2.postal_code`, `area_km2`, `reported_population`; và `legal_documents_v2.source_citation`. Các khóa nội bộ `unit_id` và `legal_document_id` liên kết hồ sơ, không xuất ra JSON. API không trả các trường bổ sung.

`migrations/` là thư mục SQLx duy nhất. `migrate_database migrations` chạy theo số phiên bản: thay đổi schema, nạp dữ liệu chuyển đổi ở `0014`, nạp danh mục ban đầu ở `0015_seed_administrative_catalog_v1.sql` và `0016_seed_administrative_catalog_v2.sql`. Hai tệp nạp danh mục chỉ ghi khi bảng tương ứng trống. Việc đánh lại số seed không tương thích với DB đã áp dụng `0020`–`0021` hoặc đã dùng `0015` cho schema địa chỉ. Xem [nâng cấp PostgreSQL](../../README.md#nâng-cấp-postgresql) trước khi chọn DB đích.

`src/bin/catalog_data/` xử lý riêng bộ JSON bên ngoài: `dataset.rs` định nghĩa cấu trúc và tên tệp, `import.rs` thay mỗi danh mục trong một giao dịch, `export.rs` đọc cùng một snapshot PostgreSQL và công bố bộ tệp hoàn chỉnh ở một đường dẫn mới. Xem [quy trình nạp và xuất](../../README.md#nạp-và-xuất-dữ-liệu) và [nâng cấp PostgreSQL](../../README.md#nâng-cấp-postgresql).

## Quan hệ chuyển đổi hành chính

`administrative_conversion_units` lưu định danh tại hai danh mục đã đối chiếu. `administrative_conversion_edges` liên kết mã v1 và v2 nhiều-nhiều và trỏ tới `administrative_conversion_sources`. Khóa cặp mã loại bỏ đích trùng; chỉ mục theo mã cũ và mã mới phục vụ hai hướng. Hồ sơ tách khỏi vòng lặp thay toàn bộ các bảng tra cứu khi import. Khi đọc, API kiểm tra mã, cấp, tên đầy đủ và cấp cha của hồ sơ với danh mục đang nạp; một mã tái sử dụng không tự tạo quan hệ. API gateway chỉ nhận mảng địa chỉ đích qua `/api/cv/*` (không kèm quan hệ/căn cứ trong dữ liệu đối chiếu). Xem [nguồn và phạm vi](../api/conversion.md#nguồn-và-phạm-vi).

## Đường đọc và hiệu năng

- Khi `CATALOG_CACHE_TTL_SECONDS` khác `0`, mỗi phiên bản có một snapshot bất biến theo generation cho cả `vn` và `en`. Loader dùng chính biểu thức PostgreSQL của SQL fallback cho tên, tên đầy đủ, nhãn loại và slug; Rust không tự viết lại chuyển ngữ hoặc slug. Cây, danh sách tỉnh, tra cứu con, `/path` và HEAD dùng snapshot; v2 rỗng vẫn trả `503 DATASET_UNAVAILABLE`.
- Snapshot có chỉ mục theo cấp/mã, cấp/slug và chỉ mục con theo chỉ số đơn vị cha; danh sách tỉnh và cây giữ nguyên thứ tự SQL. Khi tra theo mã, con của cha được sắp theo mã tăng dần; khi slug cha khớp nhiều đơn vị, hợp nhất con của tất cả cha khớp rồi sắp theo mã. Chuỗi tổ tiên được dựng sẵn cho `/path`.
- JSON thành công được serialize một lần và tái sử dụng theo khóa gồm route, cấp và giá trị tra cứu (cây phân biệt GET/HEAD); phiên bản, locale và generation nằm trong snapshot sở hữu khóa. Mỗi snapshot giới hạn 128 response và tổng 16 MiB JSON; khi đầy dọn cache rồi chèn, payload quá giới hạn không được cache. Đổi generation loại bỏ toàn bộ snapshot và response cache cũ. Lỗi không được cache.
- `CATALOG_REFRESH_INTERVAL_MS` mặc định `1000`: trong cửa sổ này request dùng RAM, không truy vấn DB. Hết cửa sổ, một khóa single-flight theo phiên bản kiểm tra `MAX(id)` một lần; nếu generation đổi, chưa có snapshot hoặc hết TTL thì nạp đồng thời cả hai locale rồi thay snapshot nguyên khối. Interval `0` kiểm tra generation mỗi request. Sau import, dữ liệu mới có thể trễ tối đa interval cộng thời gian nạp. `CATALOG_CACHE_TTL_SECONDS=0` bypass hoàn toàn snapshot và giữ SQL trực tiếp.
- Mỗi lần import thay toàn bộ danh mục bằng ID tự sinh mới trong một giao dịch. Lỗi generation check hoặc refresh trả lỗi DB, không phục vụ snapshot cũ cho request đó. Không dùng Redis hay cache HTTP. Nếu cập nhật trực tiếp SQL ngoài importer, reset sequence hoặc phục hồi DB mà vẫn chạy API, phải đặt interval `0`, tắt cache trước hoặc khởi động lại mọi replica.
- Thống kê RAM nằm trong `LOG_DIRECTORY/vietgeo-log-health.json`, mục `cache`: giữ tổng `hits`, `misses`, `hit_rate_percent` và hai slot `v1_tree`, `v2_tree`. Hai slot đếm JSON cache của các GET cây mặc định `local=vn`; HEAD và các truy vấn khác vẫn dùng snapshot nhưng không làm tăng hai slot này. Monitor cập nhật khoảng một giây khi số liệu đổi. Counter theo process, reset khi restart; tỷ lệ là `100 × hits / (hits + misses)`, `null` khi chưa có lượt tra.
- Pool mặc định min 2/max 10 phục vụ refresh, SQL fallback và conversion; hot path trong cửa sổ refresh không chiếm kết nối. Không thêm index mới vì dữ liệu đã được nạp vào RAM; SQL fallback vẫn dùng các index hiện có.
- Pool mặc định min 2/max 10, acquire mặc định 5 s (bao gồm queue, handshake và kiểm tra kết nối), timeout khởi tạo riêng 5 s; CLI dùng kết nối PostgreSQL trực tiếp. Target `sqlx::pool::acquire` có cảnh báo acquire thành công chậm (> 2 s); dùng `LOG_LEVEL=trace` ngắn hạn để lấy từng mẫu `aquired_after_secs` (tên trường SQLx), tách khỏi thời gian chạy câu SQL. Timeout acquire không có mẫu thành công. Tính tổng kết nối của các instance và dự phòng cho nhập dữ liệu và quản trị. Khởi động API không chạy migration hoặc nạp dữ liệu.

## HTTP và quan sát

- Request ID UUIDv4 chỉ do server sinh, xuất ở response và tracing span. Access event ghi method, template (hoặc `<unmatched>`), status, latency, địa chỉ IP đã xác định, họ User-Agent. Không ghi raw query, request body, giá trị User-Agent tùy ý, credentials hoặc lỗi driver đầy đủ. Sự kiện theo module/target và timestamp.
- Logging dùng `tracing-subscriber` và một worker/queue hữu hạn 1.024 dòng cho mỗi sink. Khi đầy, producer chờ như trước; không tự ý bỏ log để giữ latency. File vượt ngưỡng tối đa một dòng nguyên vẹn, archive giữ hậu tố thời gian. Lỗi ghi, mở lại hoặc xoay file được tính, không báo ghi thành công giả.
- Monitor độc lập ghi `LOG_DIRECTORY/vietgeo-log-health.json` khi counter đổi và heartbeat mỗi 10 s. Mỗi sink có `submitted`, `written`, `queue_full`, `lost` (không ghi đủ bản ghi) và `io_errors` (gồm flush). Bản ghi đang chờ hoặc chưa xác nhận khi shutdown không được cộng vào `lost`; `written` không bảo đảm bền vững sau mất điện. Monitor không gửi sự kiện qua queue log. Mỗi process có thư mục riêng; cảnh báo heartbeat stale từ bên ngoài để phát hiện cả monitor bị kẹt hoặc filesystem hỏng.
- Rate limit token bucket cục bộ, state giới hạn 16.384 IP; thu hồi bucket đã idle và refill đầy. Khi đầy không đuổi bucket đang hoạt động để cấp quota mới. `LOG_LEVEL=trace` bổ sung `lock_wait_ns`, đo thời gian lấy mutex, không gồm xử lý bucket. Forwarded IP chỉ nhận từ peer nằm trong CIDR tin cậy, phân tích chuỗi từ phải sang trái đến IP không tin cậy. Không tin dữ liệu malformed; vẫn dùng IP socket.
- Sau rate limit, giới hạn đồng thời chặn sớm trước khi nhận body hoặc gọi handler. Lỗi `503 SERVER_BUSY` có `Retry-After: 1`; lỗi HTTP không được cache. HTTP deadline và giới hạn body áp dụng cả khi handler không đọc body. CORS mặc định tắt; allowlist không credentials, có `Vary`. Swagger UI dùng CSP cùng origin và bundle vendored. TLS và giới hạn kết nối/header đặt tại ingress.
- Liveness không truy vấn DB và không dùng slot xử lý. Readiness có bốn slot riêng và dùng cùng PgPool với giới hạn 1 s. Nó kiểm tra có dòng cấp xã trong cả hai danh mục; các FK bảo đảm dòng đó có đủ cấp cha. Đây không phải phép kiểm tra toàn bộ số dòng. Server nghe `Ctrl+C` và `SIGTERM` (Unix) hoặc `Ctrl+Break` (Windows), ngừng nhận kết nối, drain rồi đóng PgPool và flush log.
