# Kiến trúc và vận hành VietGeo

```mermaid
flowchart LR
    M[HTTP policy] --> H[Router và handler]
    H --> S[Service]
    S --> R[Repository]
    S --> C[(Redis tùy chọn)]
    R --> P[(PostgreSQL)]
    I[Migration và importer CLI] --> P
```

`server.rs` lắp config, logging, PostgreSQL, Redis và HTTP; `main.rs` chỉ khởi động runtime. Router gắn đường dẫn với handler. Handler giải mã path/query, gọi service, đóng gói envelope. Service áp dụng quy tắc riêng của mỗi danh mục; với v2, service chọn snapshot active và điều phối cache/repository. Repository dùng tham số bind và chỉ chọn cột cần thiết. V1 và v2 dùng chung hợp đồng lỗi, validation và quy tắc tìm kiếm (`response/`, `api/query.rs`, `api/search_sql.rs`). Không có phân trang.

## Hai danh mục PostgreSQL

| Danh mục | Cấu trúc | Ràng buộc cha |
|---|---|---|
| V1, trước 01/07/2025 | `public.pre_merge_units` có khóa chính `(level, code)`, cấp tỉnh/huyện/xã lần lượt là `1/2/3`, mã GSO có `2/3/5` chữ số | FK `(parent_level, parent_code)` trỏ lại `(level, code)`; `parent_level` sinh từ cấp của dòng. Tỉnh không có cha; huyện trỏ tới tỉnh, xã trỏ tới huyện. |
| V2, từ 01/07/2025 | `administrative_units` chỉ chứa đơn vị hiện hành của từng snapshot. Khóa `(dataset_version_id, level, code)` phân biệt đơn vị giữa các snapshot; cấp tỉnh/xã là `1/2`. `province_profiles`, `ward_profiles` và `legal_documents` phục vụ chi tiết. | FK của cấp xã trỏ tới tỉnh trong cùng snapshot. Không có cấp huyện hoặc cột phân loại catalog. |

V1 nạp từ `data/v1/`; v2 công bố bằng `import_dataset plan`/`apply` từ định dạng 5 ở gốc `data/`. Hai thao tác không thay nhau: v1 không có registry snapshot, còn `plan` của v2 chỉ so sánh đơn vị hiện hành với bản active. Kết quả `catalog_data export` lấy cả hai danh mục từ PostgreSQL. Xem [quy trình nạp và xuất](../../README.md#nạp-và-xuất-dữ-liệu).

## Đường đọc và hiệu năng

- Mã và quan hệ cha dùng index. V1 lọc danh sách cấp xã theo tỉnh bằng cách lấy tập mã huyện dưới tỉnh trong cùng câu SQL; v2 lọc trực tiếp theo tỉnh cha trong snapshot. Mã cha đúng định dạng nhưng không tồn tại cho kết quả rỗng, không phải `404`.
- Mỗi cây đọc dữ liệu có thứ tự từ một câu SQL và ghép các nhánh theo quan hệ FK, không truy vấn cho từng node. Tìm tên là so khớp chuỗi con có phân biệt dấu, không phân biệt hoa/thường; có thể quét hàng của danh mục. Chỉ cân nhắc index `pg_trgm` nếu đo được điểm nghẽn trên dữ liệu thực.
- Pool mặc định min 2/max 10, acquire mặc định 5 s (bao gồm queue, handshake và kiểm tra kết nối), timeout khởi tạo riêng 5 s; importer trực tiếp dùng timeout 5 s. Tính tổng kết nối của các instance và dự phòng cho publish/quản trị. Khởi động API không chạy migration hoặc nạp dữ liệu.

## Cache

PostgreSQL là nguồn sự thật cho lựa chọn snapshot v2. Mỗi request v2 ghim một snapshot active trước khi đọc. Key Redis chứa prefix deployment, revision format cache, snapshot ID/key/hash, tài nguyên và SHA-256 của tham số đã xác thực. Không ghi raw query vào Redis key hoặc log. Với `ACTIVE_SNAPSHOT_TTL_MS=0`, request mới thấy bản active sau khi publish commit. Với TTL dương, mỗi instance dùng một mục cache trong bộ nhớ và gộp các lượt làm mới song song; không cache lỗi hoặc bản active rỗng. `/ready` đọc PostgreSQL trực tiếp. Key của bản cũ tự hết TTL. Thay prefix khi đổi deployment hoặc restore DB nếu cần cô lập key; tăng revision khi format cache không tương thích.

| Tài nguyên | TTL Redis mặc định |
|---|---|
| Chi tiết v2, danh sách tỉnh v2 không có `q` | `REDIS_UNIT_TTL_SECONDS`, 60 phút |
| Danh sách xã v2 không có `q` | `REDIS_LIST_TTL_SECONDS`, 30 phút |
| Tra cứu chính xác mã qua `q` trong v2 | `REDIS_LOOKUP_TTL_SECONDS`, 5 phút |
| Tìm theo tên v2, cây v2, toàn bộ v1 | Không cache Redis |

Chỉ cache response thành công, bỏ entry lớn hơn 256 KiB. Mỗi process dùng một kết nối Redis multiplexed; timeout connect/command và cooldown 2 s khi lỗi. Không retry vòng lặp; chỉ một request mở lại kết nối, các request khác fallback. Striped locks có số lượng cố định: sau miss, đọc lại cache khi đã lấy khóa để tránh stampede trong cùng instance. Có thể trùng DB load giữa các instance nhưng không thêm distributed lock vào đường đọc. Redis lỗi không làm fail response, không ảnh hưởng `/ready`.

## HTTP và quan sát

- Request ID UUIDv4 chỉ do server sinh, xuất ở response và tracing span. Access event ghi method, template (hoặc `<unmatched>`), status, latency, địa chỉ IP đã xác định, họ User-Agent. Không ghi raw query, request body, giá trị User-Agent tùy ý, credentials hoặc lỗi driver đầy đủ. Sự kiện theo module/target và timestamp; dùng DEBUG khi cần quan sát cache hit/miss.
- Logging dùng `tracing-subscriber`, worker queue `tracing-appender` và `file-rotate` theo dung lượng. Một file có thể vượt ngưỡng tối đa một bản ghi nguyên dòng. Giữ số file cũ có giới hạn, suffix thời gian theo đồng hồ cục bộ. Queue hữu hạn có backpressure khi quá tải thay vì bỏ log âm thầm; shutdown bình thường drain và flush theo giới hạn worker. Cấp storage riêng và theo dõi dung lượng/I/O ở production.
- Rate limit token bucket cục bộ, state giới hạn 16.384 IP; thu hồi bucket đã idle và refill đầy. Khi đầy không đuổi bucket đang hoạt động để cấp quota mới. Không phụ thuộc Redis. Forwarded IP chỉ nhận từ peer nằm trong CIDR tin cậy, phân tích chuỗi từ phải sang trái đến IP không tin cậy. Không tin dữ liệu malformed; vẫn dùng IP socket.
- Sau rate limit, giới hạn đồng thời chặn sớm trước khi nhận body hoặc gọi handler. Lỗi `503 SERVER_BUSY` có `Retry-After: 1`; lỗi HTTP không được cache. HTTP deadline và giới hạn body áp dụng cả khi handler không đọc body. CORS mặc định tắt; allowlist không credentials, có `Vary`. Swagger UI dùng CSP cùng origin và bundle vendored. TLS và giới hạn kết nối/header đặt tại ingress.
- Liveness không truy vấn DB và không dùng slot xử lý. Readiness có một slot riêng và dùng cùng PgPool với giới hạn 1 s. Nó kiểm tra trực tiếp có dòng cấp xã ở v1 và trong snapshot v2 active; các FK bảo đảm dòng đó có đủ cấp cha. Đây không phải phép kiểm tra toàn bộ số dòng. Readiness không phụ thuộc Redis hoặc TTL lựa chọn bản active. Server nghe `Ctrl+C` và `SIGTERM` (Unix) hoặc `Ctrl+Break` (Windows), ngừng nhận kết nối, drain rồi đóng PgPool và flush log.
