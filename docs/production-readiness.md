# Kiểm chứng production readiness

Đây là báo cáo lịch sử của buổi rehearsal. Mẫu Nginx và script probe dùng trong buổi đo không thuộc luồng Compose VPS hiện tại và đã được gỡ khỏi cây mã. Xem [hướng dẫn deploy hiện hành](../README.md#deploy-qua-github-actions-và-docker-hub).

## Kết luận

**PARTIAL — đã đạt rehearsal cục bộ, chưa chứng nhận deployment production.** Không dùng database, chứng chỉ hay secrets production. Các bài kiểm thử chạy với binary Rust release, PostgreSQL 17.6 riêng, Nginx/Windows 1.30.9 và TLS được client xác minh bằng CA test. Bản Nginx được tải từ nginx.org và xác minh chữ ký OpenPGP. Native Windows Nginx không đại diện hiệu năng Linux/VPS production. Không commit, push hay triển khai production trong đợt kiểm chứng này.

## Thay đổi

- Giữ chính sách backpressure khi queue log đầy, không thêm chế độ tự bỏ bản ghi. Queue hữu hạn riêng cho từng sink; theo dõi `queue_full`, lỗi I/O, bản ghi không ghi đủ và heartbeat độc lập. Worker xoay file xử lý lỗi mở lại/rename/prune thay vì báo thành công khi không mở được file. Gỡ dependency `tracing-appender` đã không còn dùng; không thêm crate.
- Mẫu `deploy/nginx.conf`: TLS 1.2/1.3, giới hạn socket/request đồng thời, timeout đọc header/body, ghi response và upstream; không cache hay rewrite API response. Proxy đặt lại XFF thay vì nối giá trị từ client.
- Bật target SQLx acquire với mức TRACE khi cần đo; mutex rate limiter ghi thời gian chờ khi TRACE, ghi sau khi nhả lock. Giữ nguyên pool min/max 2/10 và rate limiter một mutex.
- CLI cấu hình DB trả lỗi có kiểu và exit 1, không panic. Không phụ thuộc APP_PORT khi chỉ nhập/xuất DB.
- Export yêu cầu đường dẫn mới, chuẩn bị đủ năm file trong thư mục staging cùng filesystem rồi rename cả bộ; không mặc định ghi đè `data/`. Kiểm tra cả số xã báo cáo trong snapshot. Đã có kiểm thử lỗi chuẩn bị và xung đột đích.
- Service dựng cây trả lỗi nội bộ với dữ liệu sai cấp/thứ tự thay cho ba vị trí `expect`; không đổi response thành công.

## Kết quả kiểm thử

| Nhóm | Kết quả | Phạm vi đã chạy |
|---|---|---|
| Format/check/Clippy | PASS | `cargo fmt --check`; `cargo check --locked --all-targets`; `cargo clippy --locked --all-targets -- -D warnings` |
| Unit test | PASS | `cargo test --locked`: 20 test đạt, 1 acceptance ignored theo thiết kế |
| PostgreSQL acceptance | PASS | `cargo test --locked --test postgres_dataset -- --ignored --test-threads=1 --nocapture`; DB mới `vietgeo_verify` trên cluster loopback riêng; migration/upgrade/rollback, PK/FK/constraints, import/export và parity nguồn |
| API/Postman qua TLS | PASS | Newman 6.2.2: 12 request, 24 assertion, không có lỗi; không gọi Postman API từ xa |
| Queue log đầy/sink lỗi | PASS | Test sink có gate: producer chờ khi đầy, đủ 3/3 bản ghi sau khi mở gate, lost=0. Test file bị chặn: lost=1, io_errors=1; khôi phục ghi bản tiếp theo thành công. Test rotation, lọc level và request context cũ vẫn đạt |
| Header chậm | PASS | Một kết nối TLS không kết thúc header; ingress đóng/trả 408 sau 4,994 s |
| Body chậm | PASS | Một GET tới `/health` với Content-Length 4 nhưng chỉ gửi 1 byte; ingress trả 408 sau 5,005 s |
| Client ngừng nhận | PASS với fixture | TLS tới origin thử nghiệm trả 64 MiB; dừng đọc, receive buffer 1.024 byte; ingress ngắt sau 10,011 s, chỉ gửi 147.298 byte. Đây là kiểm chứng send_timeout, không giả dữ liệu danh mục thành 64 MiB |
| Connection cap | PASS | Giữ 32 request đã có header và body chưa đủ; request thứ 33 bị ingress trả 503, không có request ID origin |
| Cache/import | PASS | Kiểm tra với CLI cũ: nạp lần lượt từng danh mục từ process riêng; mỗi lần chỉ làm mới hai cache của danh mục tương ứng, API không restart |
| PostgreSQL mất kết nối | PASS | Dừng cluster test khi cache nóng: `/health` 200, `/ready` 503 NOT_READY, cây v1 và danh sách xã v2 trả 503 DATABASE_UNAVAILABLE cùng no-store. Khởi động DB lại: readiness phục hồi |
| Secrets/schema/dữ liệu | PASS theo phạm vi thao tác | Không đọc `.env` repo; chỉ dùng credentials test tự sinh. Không sửa migration hoặc JSON nguồn; không thêm Redis |
| Linux/VPS thật | CHƯA KIỂM CHỨNG | Cần chạy lại với ingress, DNS/chứng chỉ, filesystem log, supervisor và tài nguyên đích |

Lượt check đầu bắt được thiếu import `ErrorKind`, đã sửa; Clippy bắt vị trí module test, đã di chuyển. Chuỗi kiểm tra cuối sạch cảnh báo. Nginx/Windows không nhận prefix dùng short-name 8.3 ở môi trường này; dùng đường dẫn canonical và tạo thư mục temp của Nginx trước khi chạy. Không phải lỗi cấu hình production Linux.

## Benchmark TLS

Bun fetch keep-alive, xác minh CA, thời gian tính đến hết response body. Logging console, file và access log đều bật. Pool min/max 2/10. Với bài capacity, rate limit vẫn bật nhưng quota nâng lên 100.000/s, burst 100.000 **chỉ trong process test**, tránh biến kết quả thành phép đo từ chối. Không đổi giá trị mặc định của dự án. Không ngoại suy SLO hay throughput VPS từ loopback Windows.

Hỗn hợp gồm 12 route danh mục, hai lượt tìm tên v1, một lượt sort tên v2 và một lượt lọc cha v1; mỗi lượt 256 request, warm-up tách riêng.

| Concurrency | p50 ms | p95 ms | p99 ms | Trung bình ms | Request/s | HTTP 200 | 429/503/504 | CPU API ms | CPU Nginx ms | Peak working set API MiB | Peak worker Nginx MiB |
|---|---:|---:|---:|---:|---:|---:|---|---:|---:|---:|---:|
| 4 | 5,916 | 31,392 | 37,059 | 10,595 | 372,13 | 256 | 0/0/0 | 500,00 | 515,63 | 15,63 | 13,80 |
| 16 | 30,862 | 135,341 | 178,259 | 41,821 | 373,24 | 256 | 0/0/0 | 250,00 | 656,25 | 16,57 | 14,50 |

CPU là CPU time tích lũy trong cửa sổ đo, không phải phần trăm CPU. Peak working set là bộ đếm high-water theo vòng đời process của Windows; master Nginx có peak 12,02 MiB, CPU time tăng 0 ms trong hai cửa sổ. Concurrency 16 không tăng throughput đáng kể nhưng tăng latency: chưa có bằng chứng để tăng pool.

Mỗi endpoint dưới đây: 40 request, concurrency 4, warm cache, tất cả 200. p99 với 40 mẫu là mẫu lớn nhất.

| GET | p50 ms | p95 ms | p99 ms | Trung bình ms | Byte |
|---|---:|---:|---:|---:|---:|
| `/api/v1/` | 36,286 | 38,523 | 39,488 | 36,345 | 755519 |
| `/api/v1/p/` | 1,412 | 1,860 | 1,927 | 1,485 | 4281 |
| `/api/v1/p/01` | 0,971 | 1,334 | 1,436 | 1,006 | 71 |
| `/api/v1/d/` | 3,859 | 5,232 | 5,852 | 4,068 | 48475 |
| `/api/v1/d/001` | 0,871 | 1,102 | 1,161 | 0,898 | 66 |
| `/api/v1/w/` | 32,378 | 37,884 | 39,011 | 32,130 | 694918 |
| `/api/v1/w/00001` | 0,896 | 1,112 | 1,139 | 0,925 | 71 |
| `/api/v2/` | 11,402 | 14,109 | 14,217 | 11,381 | 233008 |
| `/api/v2/p/` | 1,487 | 1,913 | 1,986 | 1,513 | 2323 |
| `/api/v2/p/01` | 1,086 | 1,678 | 1,867 | 1,136 | 71 |
| `/api/v2/w/` | 11,412 | 14,617 | 15,606 | 11,698 | 230346 |
| `/api/v2/w/00008` | 1,101 | 1,935 | 2,008 | 1,200 | 73 |

Quota mặc định 10/s burst 20: đợt 64 request concurrency 4 cho 20 HTTP 200 và 44 HTTP 429; không có 503/504. HTTP 429 vẫn có request ID origin. Đây là quota hoạt động, không phải 542 request dữ liệu thành công mỗi giây.

## Acquire pool và mutex riêng

Đợt TRACE riêng, cùng ingress TLS, vẫn bật cả logging và rate limit (quota capacity). SQLx đo acquire gồm hàng chờ, kiểm tra kết nối/handshake; không gồm thực thi query. Không gọi đó là thời gian thuần đợi semaphore. SQLx chỉ xuất mẫu acquire thành công. Mutex đo từ trước lock tới lấy lock thành công; ghi trace sau khi nhả lock.

| Tải | Mẫu | Acquire p50/p95/p99 ms | Acquire TB ms | Mutex p50/p95/p99 µs | Mutex max µs |
|---|---:|---|---:|---|---:|
| Tìm tên v1, concurrency 24 | 128 | 45,243 / 66,860 / 83,764 | 44,842 | 0,1 / 0,1 / 0,4 | 0,4 |
| Chi tiết tỉnh v1, concurrency 16 | 128 | 0,183 / 0,380 / 1,324 | 0,242 | 0,0 / 0,1 / 0,5 | 0,5 |

Độ phân giải đồng hồ có thể cho mẫu 0 ns. Không đo tình huống đầy 16.384 bucket hoặc prune đồng thời trong các đợt này; không tuyên bố đã loại trừ mọi contention. Không chỉnh pool/limiter dựa trên suy đoán. Monitor log ở cuối bài test: cả hai sink submitted=written=860, queue_full=lost=io_errors=0.

## Giới hạn và điều kiện triển khai

- Backpressure vẫn có thể kéo latency khi sink treo; đổi sang bỏ access log cần phê duyệt riêng. Theo dõi heartbeat/counter bên ngoài, cấp storage riêng. Shutdown chờ tối đa 1 s mỗi worker, giống nguyên tắc drain hữu hạn trước đây; nếu chưa drain xong thì chưa biết kết quả của các record đang chờ. `written` không phải fsync/durability guarantee.
- Timeout body/send Nginx là khoảng không tiến triển giữa I/O, không phải deadline toàn response. API có deadline xử lý body/request riêng. `limit_conn` chỉ đếm sau đủ header; giới hạn socket worker và header timeout bảo vệ phần trước đó. Chưa diễn tập bão kết nối hay slow client nhỏ giọt mãi ở production.
- Các lỗi ingress/transport có thể là HTML, không phải envelope ứng dụng. Không map/rewrite thành business code. Không bật cache HTTP, Redis hay nén trong đợt này.
- Export atomic về khả năng nhìn thấy bộ file trên filesystem local hỗ trợ rename cùng filesystem, không thay thế backup hay bảo đảm bền vững khi mất điện. Chỉ một bên quản lý đường dẫn xuất; không có công cụ khác tạo/đổi đích đồng thời. JSON nguồn không thay đổi.
- Cache chỉ dùng writer CLI; cập nhật SQL trực tiếp/reset identity/restore khi API chạy cần tắt cache trước hoặc restart mọi replica.
- Trước rollout: chọn host/cert thật, ulimit/supervisor, storage và giám sát heartbeat; chạy lại cùng workload trên Linux staging và chốt SLO. Không tự nhận production-ready khi chưa có kết quả đó.

## Tệp thay đổi chưa commit

Danh sách gồm thay đổi audit trước đó đang có trong checkout và nhóm production readiness này. Không có tệp dự án bị xóa.

| Nhóm | Tệp |
|---|---|
| Logging/dependency | `src/logging.rs`, `Cargo.toml`, `Cargo.lock` |
| Cấu hình/pool/server | `.env.example`, `src/config/env.rs`, `src/config/mod.rs`, `src/config/server.rs`, `src/database/mod.rs`, `src/server.rs` |
| API/cache/query | `src/api/mod.rs`, `src/api/search_sql.rs`, `src/api/units/cache.rs` (mới), `src/api/units/handler.rs`, `src/api/units/mod.rs`, `src/api/units/model.rs`, `src/api/units/repository.rs`, `src/api/units/service.rs` |
| HTTP | `src/middleware/rate_limit.rs` |
| CLI/script | `src/bin/catalog_data.rs`, `src/bin/migrate_database.rs`, `package.json`, `scripts/read-api.js`, `scripts/sync-postman.js`, `scripts/verify-ingress.py` (mới) |
| Ingress | `deploy/nginx.conf` (mới) |
| Regression | `tests/postgres_dataset.rs`, `tests/postgres_dataset/api.rs` |
| Tài liệu/collection | `README.md`, `docs/architecture/api.md`, `docs/api/v2.md`, `docs/api/vietgeo.postman_collection.json`, `docs/production-readiness.md` (mới) |

## Đề xuất commit

Sau khi người dùng duyệt thay đổi, có thể commit nhóm `Harden production logging, ingress and catalog tooling` cùng các thay đổi audit chưa commit trước đó; cần ghi rõ thay đổi CLI export nay đòi hỏi đích mới. Không commit artifact benchmark chứa cert/key/credentials test. Chưa push và chưa áp dụng production.
