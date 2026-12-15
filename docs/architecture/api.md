# Kiến trúc và vận hành VietGeo

```mermaid
flowchart LR
    M[HTTP policy] --> H[Router và handler]
    H --> S[Service]
    S --> R[Repository]
    R --> P[(PostgreSQL)]
    I[Migration và importer CLI] --> P
```

`server.rs` lắp config, logging, PostgreSQL và HTTP; `main.rs` chỉ khởi động runtime. `src/modules/mod.rs` lắp các router theo module.

## Sửa API ở đâu?

- `src/modules/v1/`: danh mục lịch sử theo cây tỉnh → huyện → xã.
- `src/modules/v2/`: danh mục hiện hành theo cây tỉnh → xã.
- `src/modules/app_check/`: `/`, `/health` và `/ready`.
- `src/modules/convert/`: chuyển đổi địa chỉ hai chiều dựa trên hồ sơ lịch sử.

Các module nghiệp vụ dùng bố cục sau:

| Tệp | Trách nhiệm |
|---|---|
| `mod.rs` | Khai báo module, URL và phương thức HTTP |
| `handler.rs` | Đọc request, gọi service, trả response |
| `service.rs` | Xử lý nghiệp vụ và điều phối truy xuất dữ liệu |
| `repository.rs` | Truy vấn PostgreSQL |
| `model.rs` | Kiểu và hằng nội bộ của module |
| `dto.rs` | Cấu trúc JSON của module |

`src/modules/catalog/` chỉ chứa phần dùng chung của v1/v2. Sửa cấu trúc tham số HTTP ở `catalog/dto.rs`, sửa quy tắc kiểm tra tham số ở `catalog/query.rs`; kiểu danh mục, trợ giúp SQL và cache cũng nằm trong thư mục này. `src/modules/documentation/` phục vụ OpenAPI và Swagger UI; module này không có tầng truy cập dữ liệu.

V1 và v2 dùng chung hợp đồng lỗi trong `src/response/`. Tất cả phản hồi thành công của v1/v2 là mảng JSON trực tiếp; tra cứu theo mã trả đúng một phần tử. Đối tượng đơn vị có `code`, `name`, `full_name`, `type`, `slug`; nhánh cây có thêm mảng con. Không có phân trang.

## Hai danh mục PostgreSQL

`public.administrative_units_v1` và `public.administrative_units_v2` có cùng bảy cột nghiệp vụ với JSON: `level`, `code`, `name`, `full_name`, `type`, `parent_code`, `slug`. `(level, code)` là duy nhất trong mỗi bảng. Khóa ngoại `(parent_level, parent_code)` tham chiếu `(level, code)` trong cùng bảng; ở cấp tỉnh cả hai trường cha là `NULL`. `id` là khóa chính tự sinh và `parent_level` được sinh từ `level`; cả hai là cột nội bộ, không xuất ra JSON. PostgreSQL tính và lưu `slug` từ `name`; CLI kiểm tra slug trong tệp nhập theo giá trị được sinh và xuất chính giá trị đã lưu.

| Danh mục | Cấp và độ dài mã | Quan hệ |
|---|---|---|
| V1, trước 01/07/2025 | Tỉnh/huyện/xã: cấp `1/2/3`, mã `2/3/5` chữ số | Tỉnh → huyện → xã |
| V2, từ 01/07/2025 | Tỉnh/xã: cấp `1/2`, mã `2/5` chữ số | Tỉnh → xã |

`public.unit_types` là danh mục loại đơn vị dùng chung, mỗi `key` có một dòng. Cột `type` cùng với `level` tham chiếu `(key, level_v1)` hoặc `(key, level_v2)`. `NULL` nghĩa là loại không dùng ở phiên bản đó. Ví dụ, `ward` ở cấp 3 của v1 và cấp 2 của v2; loại cấp huyện và `township` chỉ có ở v1, `special_zone` chỉ có ở v2.

Các trường v2 bổ sung giữ cùng tên khi xuất JSON từ các bảng chuẩn hóa: `province_details_v2.reported_child_count`; `ward_details_v2.postal_code`, `area_km2`, `reported_population`; và `legal_documents_v2.source_citation`. Các khóa nội bộ `unit_id` và `legal_document_id` liên kết hồ sơ, không xuất ra JSON. API không trả các trường bổ sung.

`catalog_data import-all data` nạp lần lượt `data/v1/` và `data/v2/`, mỗi danh mục trong một giao dịch riêng. `catalog_data export` đọc cùng một snapshot PostgreSQL và công bố cả bộ tệp ở một đường dẫn mới sau khi ghi xong; không xuất manifest. Xem [quy trình nạp và xuất](../../README.md#nạp-và-xuất-dữ-liệu) và [nâng cấp PostgreSQL](../../README.md#nâng-cấp-postgresql).

## Quan hệ chuyển đổi hành chính

`administrative_conversion_units` lưu định danh tại hai danh mục đã đối chiếu. `administrative_conversion_edges` liên kết mã v1 và v2 nhiều-nhiều và trỏ tới `administrative_conversion_sources`. Khóa cặp mã loại bỏ đích trùng; chỉ mục theo mã cũ và mã mới phục vụ hai hướng. Hồ sơ tách khỏi vòng lặp thay toàn bộ các bảng tra cứu khi import. Khi đọc, API kiểm tra mã, cấp, tên đầy đủ và cấp cha của hồ sơ với danh mục đang nạp; một mã tái sử dụng không tự tạo quan hệ. API gateway chỉ nhận mảng địa chỉ đích qua `/api/cv/*` (không kèm quan hệ/căn cứ trong dữ liệu đối chiếu). Xem [nguồn và phạm vi](../api/conversion.md#nguồn-và-phạm-vi).

## Đường đọc và hiệu năng

- Cache trong tiến trình chỉ giữ JSON thành công của GET cây và danh sách xã/phường mặc định của v1/v2. Các bộ lọc, `sort=name`, chi tiết, HEAD và probe đọc trực tiếp PostgreSQL. Cache có bốn ô theo phiên bản/route, tối đa 1 MiB mỗi ô; cùng một ô chỉ có một yêu cầu dựng lại tại một thời điểm. V2 chưa được nạp trả `503 DATASET_UNAVAILABLE`.
- Mỗi lượt dùng cache kiểm tra `MAX(id)` qua khóa chính PostgreSQL. Mỗi lần import thay toàn bộ danh mục bằng ID tự sinh mới trong một giao dịch, nên request bắt đầu sau commit không dùng kết quả cũ. TTL chỉ giới hạn thời gian tái sử dụng kết quả cùng thế hệ (mặc định 300 giây; đặt `CATALOG_CACHE_TTL_SECONDS=0` để tắt). Không phục vụ cache cũ khi lỗi DB. Không dùng Redis hay cache HTTP. Nếu cập nhật trực tiếp SQL ngoài importer, reset sequence hoặc phục hồi DB mà vẫn chạy API, phải tắt cache trước hoặc khởi động lại mọi replica.
- Thống kê RAM nằm trong `LOG_DIRECTORY/vietgeo-log-health.json`, mục `cache`: tổng `hits`, `misses`, `hit_rate_percent` và theo bốn slot `v1_tree`, `v1_wards`, `v2_tree`, `v2_wards`. Monitor cập nhật khoảng một giây khi số liệu đổi; không ghi file hay log INFO cho mỗi request. Counter độc lập mỗi process, reset khi restart, không reset khi TTL hết hoặc import. Tỷ lệ là `100 × hits / (hits + misses)`, `null` khi chưa có lượt tra cache.
- Hit chỉ tính khi thực sự tái sử dụng JSON. Miss tính khi request đủ điều kiện cache nhưng không có dữ liệu dùng được, kể cả load/serialize thất bại; không có nghĩa đã ghi cache thành công. Request bypass (bộ lọc, chi tiết, HEAD, cache tắt) và lỗi đọc thế hệ DB không tính hit/miss. Request chờ single-flight được tính hit nếu tái sử dụng kết quả vừa nạp. Snapshot đồng thời mang tính quan sát, không phải số liệu tính phí.
- Mã và quan hệ cha dùng index. V1 lọc danh sách cấp xã theo tỉnh qua cấp huyện; v2 lọc theo tỉnh cha. Khi danh mục đã được nạp, mã cha đúng định dạng nhưng không tồn tại cho kết quả `[]`, không phải `404`.
- Mỗi cây đọc dữ liệu có thứ tự từ một câu SQL và ghép các nhánh theo quan hệ FK, không truy vấn cho từng node. Cấp hoặc thứ tự dòng vi phạm bất biến trả lỗi nội bộ thay vì panic. Tìm tên là so khớp chuỗi con có phân biệt dấu, không phân biệt hoa/thường; có thể quét hàng của danh mục. Chỉ cân nhắc index `pg_trgm` nếu đo được điểm nghẽn trên dữ liệu thực.
- Pool mặc định min 2/max 10, acquire mặc định 5 s (bao gồm queue, handshake và kiểm tra kết nối), timeout khởi tạo riêng 5 s; CLI dùng kết nối PostgreSQL trực tiếp. Target `sqlx::pool::acquire` có cảnh báo acquire thành công chậm (> 2 s); dùng `LOG_LEVEL=trace` ngắn hạn để lấy từng mẫu `aquired_after_secs` (tên trường SQLx), tách khỏi thời gian chạy câu SQL. Timeout acquire không có mẫu thành công. Tính tổng kết nối của các instance và dự phòng cho nhập dữ liệu và quản trị. Khởi động API không chạy migration hoặc nạp dữ liệu.

## HTTP và quan sát

- Request ID UUIDv4 chỉ do server sinh, xuất ở response và tracing span. Access event ghi method, template (hoặc `<unmatched>`), status, latency, địa chỉ IP đã xác định, họ User-Agent. Không ghi raw query, request body, giá trị User-Agent tùy ý, credentials hoặc lỗi driver đầy đủ. Sự kiện theo module/target và timestamp.
- Logging dùng `tracing-subscriber` và một worker/queue hữu hạn 1.024 dòng cho mỗi sink. Khi đầy, producer chờ như trước; không tự ý bỏ log để giữ latency. File vượt ngưỡng tối đa một dòng nguyên vẹn, archive giữ hậu tố thời gian. Lỗi ghi, mở lại hoặc xoay file được tính, không báo ghi thành công giả.
- Monitor độc lập ghi `LOG_DIRECTORY/vietgeo-log-health.json` khi counter đổi và heartbeat mỗi 10 s. Mỗi sink có `submitted`, `written`, `queue_full`, `lost` (không ghi đủ bản ghi) và `io_errors` (gồm flush). Bản ghi đang chờ hoặc chưa xác nhận khi shutdown không được cộng vào `lost`; `written` không bảo đảm bền vững sau mất điện. Monitor không gửi sự kiện qua queue log. Mỗi process có thư mục riêng; cảnh báo heartbeat stale từ bên ngoài để phát hiện cả monitor bị kẹt hoặc filesystem hỏng.
- Rate limit token bucket cục bộ, state giới hạn 16.384 IP; thu hồi bucket đã idle và refill đầy. Khi đầy không đuổi bucket đang hoạt động để cấp quota mới. `LOG_LEVEL=trace` bổ sung `lock_wait_ns`, đo thời gian lấy mutex, không gồm xử lý bucket. Forwarded IP chỉ nhận từ peer nằm trong CIDR tin cậy, phân tích chuỗi từ phải sang trái đến IP không tin cậy. Không tin dữ liệu malformed; vẫn dùng IP socket.
- Sau rate limit, giới hạn đồng thời chặn sớm trước khi nhận body hoặc gọi handler. Lỗi `503 SERVER_BUSY` có `Retry-After: 1`; lỗi HTTP không được cache. HTTP deadline và giới hạn body áp dụng cả khi handler không đọc body. CORS mặc định tắt; allowlist không credentials, có `Vary`. Swagger UI dùng CSP cùng origin và bundle vendored. TLS và giới hạn kết nối/header đặt tại ingress.
- Liveness không truy vấn DB và không dùng slot xử lý. Readiness có một slot riêng và dùng cùng PgPool với giới hạn 1 s. Nó kiểm tra có dòng cấp xã trong cả hai danh mục; các FK bảo đảm dòng đó có đủ cấp cha. Đây không phải phép kiểm tra toàn bộ số dòng. Server nghe `Ctrl+C` và `SIGTERM` (Unix) hoặc `Ctrl+Break` (Windows), ngừng nhận kết nối, drain rồi đóng PgPool và flush log.
