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
- Tìm theo tên là substring đúng dấu với chuẩn hóa chữ hoa/thường tiếng Việt, có thể quét hàng của snapshot. Chỉ cân nhắc index `pg_trgm` nếu đo đạc cho thấy scan là điểm nghẽn với dữ liệu thực. Event pháp lý/hình học không được suy từ ánh xạ.
- So sánh hai snapshot tính tổng ở PostgreSQL, không tải toàn bộ hồ sơ và claim về Rust. Khi không có kết quả cache, PostgreSQL vẫn phải đối chiếu hai snapshot nhưng chỉ trả các thay đổi cần thiết.
- Pool mặc định min 2/max 10, acquire mặc định 5 s (bao gồm queue, handshake và kiểm tra kết nối), timeout khởi tạo riêng 5 s; CLI trực tiếp dùng timeout riêng 5 s. Budget pool phải tính tổng số instance và phần dự phòng cho maintenance. Khởi động API không chạy migration.

## Cache

PostgreSQL là nguồn sự thật cho lựa chọn snapshot. Mỗi request ghim một snapshot; key Redis chứa prefix deployment, revision format cache, snapshot ID/key/hash, tài nguyên và SHA-256 của tham số đã xác thực. Không ghi raw query vào Redis key hoặc log. Với `ACTIVE_SNAPSHOT_TTL_MS=0`, request mới thấy bản active sau khi publish commit. Với TTL dương, mỗi instance dùng một mục cache trong bộ nhớ và gộp các lượt làm mới song song; không cache lỗi hoặc bản active rỗng. `/ready` và truy vấn version cụ thể vẫn đọc registry trực tiếp. Key cũ tự hết TTL và vẫn dùng được cho bản được ghim. Thay prefix khi đổi deployment/restore DB nếu cần cô lập key; tăng revision khi format cache không tương thích.

| Tài nguyên | Admission và TTL mặc định |
|---|---|
| Chi tiết đơn vị, trang tỉnh đầu | 60 phút |
| Danh sách đơn vị và children | 30 phút; offset tối đa 200 |
| Tra cứu chính xác mã qua `q` | 5 phút; offset tối đa 200 |
| Danh mục cũ, ánh xạ | 30 phút khi liệt kê; 5 phút khi tra theo mã; offset tối đa 200 |
| Metadata hiện hành | 5 phút; ghim snapshot trước khi đọc |
| So sánh snapshot | 5 phút; cache theo cặp version có thứ tự, dùng lại qua các trang. Cache danh sách tới 4.096 thay đổi; cặp lớn hơn chỉ cache các số đếm và phân trang ở PostgreSQL |
| Tìm substring, danh sách/metadata bản cụ thể | Đi thẳng PostgreSQL để tránh cardinality cao hoặc cờ `active` bị cũ |

Chỉ cache response thành công, bỏ entry lớn hơn 256 KiB. Mỗi process dùng một kết nối Redis multiplexed; timeout connect/command và cooldown 2 s khi lỗi. Không retry vòng lặp; chỉ một request mở lại kết nối, các request khác fallback. Striped locks có số lượng cố định: sau miss, đọc lại cache khi đã lấy khóa để tránh stampede trong cùng instance. Có thể trùng DB load giữa các instance nhưng không thêm distributed lock vào đường đọc. Redis lỗi không làm fail response, không ảnh hưởng `/ready`.

## HTTP và quan sát

- Request ID UUIDv4 chỉ do server sinh, xuất ở response và tracing span. Access event ghi method, template (hoặc `<unmatched>`), status, latency, địa chỉ IP đã xác định, họ User-Agent. Không ghi raw query, request body, giá trị User-Agent tùy ý, credentials hoặc lỗi driver đầy đủ. Sự kiện theo module/target và timestamp; dùng DEBUG khi cần quan sát cache hit/miss.
- Logging dùng `tracing-subscriber`, worker queue `tracing-appender` và `file-rotate` theo dung lượng. Một file có thể vượt ngưỡng tối đa một bản ghi nguyên dòng. Giữ số file cũ có giới hạn, suffix thời gian theo đồng hồ cục bộ. Queue hữu hạn có backpressure khi quá tải thay vì bỏ log âm thầm; shutdown bình thường drain và flush theo giới hạn worker. Cấp storage riêng và theo dõi dung lượng/I/O ở production.
- Rate limit token bucket cục bộ, state giới hạn 16.384 IP; thu hồi bucket đã idle và refill đầy. Khi đầy không đuổi bucket đang hoạt động để cấp quota mới. Không phụ thuộc Redis. Forwarded IP chỉ nhận từ peer nằm trong CIDR tin cậy, phân tích chuỗi từ phải sang trái đến IP không tin cậy. Không tin dữ liệu malformed; vẫn dùng IP socket.
- Sau rate limit, giới hạn đồng thời chặn sớm trước khi nhận body hoặc gọi handler. Lỗi `503 SERVER_BUSY` có `Retry-After: 1`; lỗi HTTP không được cache. HTTP deadline và giới hạn body áp dụng cả khi handler không đọc body. CORS mặc định tắt; allowlist không credentials, có `Vary`. Swagger UI dùng CSP cùng origin và bundle vendored. TLS và giới hạn kết nối/header đặt tại ingress.
- Liveness không truy vấn DB và không dùng slot xử lý. Readiness có một slot riêng, kiểm tra registry và active snapshot trong 1 s bằng cùng PgPool. Redis chỉ phụ trợ. Server nghe `Ctrl+C` và `SIGTERM` (Unix) hoặc `Ctrl+Break` (Windows), ngừng nhận kết nối, drain rồi đóng PgPool và flush log.
