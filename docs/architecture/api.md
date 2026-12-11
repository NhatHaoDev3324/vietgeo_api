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

`server.rs` lắp config, logging, PostgreSQL, Redis và HTTP; `main.rs` chỉ khởi động runtime. Router gắn đường dẫn API với handler. Handler giải mã path/query, gọi service, đóng gói envelope. Service kiểm tra quy tắc dữ liệu, chọn snapshot và điều phối cache/repository. Repository dùng tham số bind và chỉ chọn cột cần thiết. Các DTO đọc là projection của SQL khi trùng hình dạng; không thêm model hay mapper copy chỉ để đủ tầng. `api/query.rs`, `api/search_sql.rs`, `api/snapshot*` và `response/` chia sẻ phân trang, validation, quy tắc tìm kiếm, snapshot và lỗi.

## Ranh giới dữ liệu và hiệu năng

- Code, parent và mappings dùng index schema hiện có. Repository phân trang bằng `limit + 1`, không `COUNT(*)` cho mỗi trang và không N+1. Lọc danh sách theo mã tỉnh dùng subquery khóa tỉnh trong cùng statement; `children` kiểm tra cha tồn tại để giữ 404, thay vì trả rỗng cho mã không tồn tại.
- Tìm theo tên là substring đúng dấu với chuẩn hóa chữ hoa/thường tiếng Việt, có thể quét hàng của snapshot. Không thêm index `pg_trgm` hoặc migration khi chưa có bằng chứng scan có vấn đề với quy mô dữ liệu thực. So sánh snapshot khác nhau vẫn cần đọc đầy đủ dữ liệu hai bản để tính tổng thay đổi; endpoint không đọc audit JSON hay file nguồn. Event pháp lý/hình học không được suy từ ánh xạ.
- Pool mặc định min 2/max 10, acquire mặc định 5 s (bao gồm queue, handshake và kiểm tra kết nối), timeout khởi tạo riêng 5 s; CLI trực tiếp dùng timeout riêng 5 s. Budget pool phải tính tổng số instance và phần dự phòng cho maintenance. Khởi động API không chạy migration.

## Cache

PostgreSQL là nguồn duy nhất để phân giải snapshot active hoặc version được chỉ định. Mỗi request pin một snapshot; key Redis chứa prefix deployment, revision format cache, snapshot ID/key/hash, tài nguyên và SHA-256 của bộ tham số đã xác thực, bao gồm filter, thứ tự, offset/limit. Không ghi raw query vào Redis key hoặc log. Không cache con trỏ active. Sau khi transaction publish hoàn tất, request mới dùng key snapshot mới; key cũ tự hết TTL và vẫn dùng được khi client chỉ định bản cũ. Thay prefix khi đổi deployment/restore DB nếu cần cô lập key. Điều chỉnh revision format cache khi DTO không còn tương thích.

| Tài nguyên | Admission và TTL mặc định |
|---|---|
| Chi tiết đơn vị, trang tỉnh đầu | 60 phút |
| Danh sách đơn vị và children | 30 phút; offset tối đa 200 |
| Tra cứu chính xác mã qua `q` | 5 phút; offset tối đa 200 |
| Metadata hiện hành | 5 phút; pin snapshot trước khi đọc |
| Tìm substring, lịch sử, danh sách/metadata bản cụ thể, so sánh snapshot | Đi thẳng PostgreSQL: tránh cardinality cao hoặc cờ `active` bị cũ |

Chỉ cache response thành công, bỏ entry lớn hơn 256 KiB. Mỗi process dùng một kết nối Redis multiplexed; timeout connect/command và cooldown 2 s khi lỗi. Không retry vòng lặp; chỉ một request mở lại kết nối, các request khác fallback. Striped locks có số lượng cố định: sau miss, đọc lại cache khi đã lấy khóa để tránh stampede trong cùng instance. Có thể trùng DB load giữa các instance nhưng không thêm distributed lock vào đường đọc. Redis lỗi không làm fail response, không ảnh hưởng `/ready`.

## HTTP và quan sát

- Request ID UUIDv4 chỉ do server sinh, xuất ở response và tracing span. Access event ghi method, template (hoặc `<unmatched>`), status, latency, địa chỉ IP đã xác định, họ User-Agent. Không ghi raw query, request body, giá trị User-Agent tùy ý, credentials hoặc lỗi driver đầy đủ. Sự kiện theo module/target và timestamp; dùng DEBUG khi cần quan sát cache hit/miss.
- Logging dùng `tracing-subscriber`, worker queue `tracing-appender` và `file-rotate` theo dung lượng. Một file có thể vượt ngưỡng tối đa một bản ghi nguyên dòng. Giữ số file cũ có giới hạn, suffix thời gian theo đồng hồ cục bộ. Queue hữu hạn có backpressure khi quá tải thay vì bỏ log âm thầm; shutdown bình thường drain và flush theo giới hạn worker. Cấp storage riêng và theo dõi dung lượng/I/O ở production.
- Rate limit token bucket cục bộ, state giới hạn 16.384 IP; thu hồi bucket đã idle và refill đầy. Khi đầy không đuổi bucket đang hoạt động để cấp quota mới. Không phụ thuộc Redis. Forwarded IP chỉ nhận từ peer nằm trong CIDR tin cậy, phân tích chuỗi từ phải sang trái đến IP không tin cậy. Không tin dữ liệu malformed; vẫn dùng IP socket.
- HTTP deadline và giới hạn body áp dụng cả khi handler không đọc body. CORS mặc định tắt; allowlist không credentials, có `Vary`. Security headers bảo vệ MIME/framing/referrer; riêng Swagger UI dùng CSP cùng origin và bundle vendored, không cần tải asset ngoài. TLS và giới hạn kết nối/header ở ingress được cấu hình ngoài API.
- Health không truy vấn DB; readiness kiểm tra registry và active snapshot trong 1 s. Redis chỉ phụ trợ. Server nghe `Ctrl+C` và `SIGTERM` (Unix) hoặc `Ctrl+Break` (Windows), ngừng nhận kết nối, drain rồi đóng PgPool và flush log.
