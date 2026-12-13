# Kiến trúc và vận hành VietGeo

```mermaid
flowchart LR
    M[HTTP policy] --> H[Router và handler]
    H --> S[Service]
    S --> R[Repository]
    R --> P[(PostgreSQL)]
    I[Migration và importer CLI] --> P
```

`server.rs` lắp config, logging, PostgreSQL và HTTP; `main.rs` chỉ khởi động runtime. Router gắn đường dẫn với handler. Handler giải mã path/query và gọi service. Tất cả phản hồi thành công của v1/v2 là mảng JSON trực tiếp; tra cứu theo mã trả đúng một phần tử. Đối tượng đơn vị chỉ có `code`, `name`, `full_name`; nhánh cây có thêm mảng con. V1 và v2 dùng chung hợp đồng lỗi, validation và quy tắc tìm kiếm (`response/`, `api/query.rs`, `api/search_sql.rs`). Không có phân trang.

## Hai danh mục PostgreSQL

`public.administrative_units_v1` và `public.administrative_units_v2` có cùng các cột: `id`, `level`, `code`, `name`, `full_name`, `type_key`, `parent_id`, `parent_level`. `id` là khóa chính tự sinh; `(level, code)` là duy nhất trong mỗi bảng. Khóa ngoại `(parent_id, parent_level)` trỏ tới `(id, level)` trong chính bảng đó. `parent_level` được sinh từ `level`; tỉnh không có cha.

| Danh mục | Cấp và độ dài mã | Quan hệ |
|---|---|---|
| V1, trước 01/07/2025 | Tỉnh/huyện/xã: cấp `1/2/3`, mã `2/3/5` chữ số | Tỉnh → huyện → xã |
| V2, từ 01/07/2025 | Tỉnh/xã: cấp `1/2`, mã `2/5` chữ số | Tỉnh → xã |

Tệp nhập/xuất vẫn dùng `parent_code`. Khi nhập, CLI tra mã cha để lưu `parent_id`; khi xuất, CLI đọc lại mã từ bản ghi cha. API không đổi.

`public.unit_types` là danh mục loại đơn vị dùng chung, mỗi `key` có một dòng. V1 tham chiếu `(key, level_v1)`, còn v2 tham chiếu `(key, level_v2)` qua khóa ngoại. `NULL` nghĩa là loại không dùng ở phiên bản đó. Ví dụ, `ward` ở cấp 3 của v1 và cấp 2 của v2; loại cấp huyện và `township` chỉ có ở v1, `special_zone` chỉ có ở v2.

Các bảng bổ trợ v2: `province_details_v2` lưu số đơn vị cấp xã theo nguồn; `ward_details_v2` lưu mã bưu chính, diện tích, dân số và liên kết đến trích dẫn trong `legal_documents_v2`. API không trả dữ liệu từ các bảng này.

V1 và v2 nạp từ `data/v1/` và `data/v2/` bằng `catalog_data import-v1` và `catalog_data import-v2`. Mỗi lệnh thay danh mục tương ứng trong một giao dịch. `catalog_data export` đọc cả hai danh mục từ PostgreSQL và ghi tệp cùng định dạng nguồn, không xuất manifest. Xem [quy trình nạp và xuất](../../README.md#nạp-và-xuất-dữ-liệu) và [nâng cấp PostgreSQL](../../README.md#nâng-cấp-postgresql).

## Đường đọc và hiệu năng

- API đọc PostgreSQL trực tiếp; truy vấn mới thấy dữ liệu đã commit mà không cần làm mới cache hoặc khởi động lại API. V2 chưa được nạp trả `503 DATASET_UNAVAILABLE`.
- Mã và quan hệ cha dùng index. V1 lọc danh sách cấp xã theo tỉnh qua cấp huyện; v2 lọc theo tỉnh cha. Khi danh mục đã được nạp, mã cha đúng định dạng nhưng không tồn tại cho kết quả `[]`, không phải `404`.
- Mỗi cây đọc dữ liệu có thứ tự từ một câu SQL và ghép các nhánh theo quan hệ FK, không truy vấn cho từng node. Tìm tên là so khớp chuỗi con có phân biệt dấu, không phân biệt hoa/thường; có thể quét hàng của danh mục. Chỉ cân nhắc index `pg_trgm` nếu đo được điểm nghẽn trên dữ liệu thực.
- Pool mặc định min 2/max 10, acquire mặc định 5 s (bao gồm queue, handshake và kiểm tra kết nối), timeout khởi tạo riêng 5 s; CLI dùng kết nối PostgreSQL trực tiếp. Tính tổng kết nối của các instance và dự phòng cho nhập dữ liệu và quản trị. Khởi động API không chạy migration hoặc nạp dữ liệu.

## HTTP và quan sát

- Request ID UUIDv4 chỉ do server sinh, xuất ở response và tracing span. Access event ghi method, template (hoặc `<unmatched>`), status, latency, địa chỉ IP đã xác định, họ User-Agent. Không ghi raw query, request body, giá trị User-Agent tùy ý, credentials hoặc lỗi driver đầy đủ. Sự kiện theo module/target và timestamp.
- Logging dùng `tracing-subscriber`, worker queue `tracing-appender` và `file-rotate` theo dung lượng. Một file có thể vượt ngưỡng tối đa một bản ghi nguyên dòng. Giữ số file cũ có giới hạn, suffix thời gian theo đồng hồ cục bộ. Queue hữu hạn có backpressure khi quá tải thay vì bỏ log âm thầm; shutdown bình thường drain và flush theo giới hạn worker. Cấp storage riêng và theo dõi dung lượng/I/O ở production.
- Rate limit token bucket cục bộ, state giới hạn 16.384 IP; thu hồi bucket đã idle và refill đầy. Khi đầy không đuổi bucket đang hoạt động để cấp quota mới. Forwarded IP chỉ nhận từ peer nằm trong CIDR tin cậy, phân tích chuỗi từ phải sang trái đến IP không tin cậy. Không tin dữ liệu malformed; vẫn dùng IP socket.
- Sau rate limit, giới hạn đồng thời chặn sớm trước khi nhận body hoặc gọi handler. Lỗi `503 SERVER_BUSY` có `Retry-After: 1`; lỗi HTTP không được cache. HTTP deadline và giới hạn body áp dụng cả khi handler không đọc body. CORS mặc định tắt; allowlist không credentials, có `Vary`. Swagger UI dùng CSP cùng origin và bundle vendored. TLS và giới hạn kết nối/header đặt tại ingress.
- Liveness không truy vấn DB và không dùng slot xử lý. Readiness có một slot riêng và dùng cùng PgPool với giới hạn 1 s. Nó kiểm tra có dòng cấp xã trong cả hai danh mục; các FK bảo đảm dòng đó có đủ cấp cha. Đây không phải phép kiểm tra toàn bộ số dòng. Server nghe `Ctrl+C` và `SIGTERM` (Unix) hoặc `Ctrl+Break` (Windows), ngừng nhận kết nối, drain rồi đóng PgPool và flush log.
