# AUDIT REPORT — VietGeo API Gateway (Dữ liệu hành chính Việt Nam)

- **Ngày:** 2026-12-16
- **Phạm vi:** Toàn bộ source code trong `D:/Job/VietGeo/vietgeo_api` (commit `7d7a617`, working tree sạch).
- **Tính chất:** Audit đọc/đo, **không** sửa source, **không** sửa schema/database, **không** xóa/thêm dữ liệu, **không** chạy migration trên database thật.
- **Ký hiệu:** `VERIFIED` = đã kiểm chứng bằng lệnh/truy vấn trên máy cục bộ; `[INFERENCE]` = suy luận từ mã, chưa đo trực tiếp; `NEEDS-VERIFY` = cần đối chiếu/kiểm tra thêm.

---

## 1. Executive Summary

VietGeo API là một API **chỉ đọc** cung cấp danh mục đơn vị hành chính Việt Nam theo hai danh mục: **v1** (63 tỉnh/thành, 696 quận/huyện, 10.035 xã/phường — trước 01/07/2025) và **v2** (34 tỉnh/thành, 3.321 xã/phường/đặc khu — từ 01/07/2025), kèm endpoint chuyển đổi địa chỉ cũ ↔ mới (`/api/cv/*`). Stack: **Rust (axum 0.8 + sqlx 0.8 + tokio) + PostgreSQL**. Kiến trúc module hóa rõ ràng, validation chặt, không có SQL injection, không chạy migration qua HTTP, dữ liệu đầy đủ và nhất quán 100% giữa file JSON nguồn và database.

**Đánh giá tổng thể:** dự án ở mức chất lượng cao về tổ chức mã, tính đúng đắn dữ liệu và bảo mật. Các vấn đề tập trung ở **hiệu năng** — cụ thể là một hằng số ẩn làm endpoint nặng nhất (`/api/v1/` cây, 1,11 MB) **không được cache** và thứ tự sắp xếp dùng collation chậm. Không phát hiện lỗi dữ liệu đã xác minh (chỉ có các nghi vấn cấp thấp), không phát hiện lỗi bảo mật nghiêm trọng.

| Mức | Số lượng | Tóm tắt |
|---|---|---|
| CRITICAL | 1 | Cây v1 (1,11 MB) vượt trần cache 1 MiB → không cache, 56 ms/request, scale tuyến tính theo tải |
| HIGH | 4 | Không hỗ trợ tìm "tên không dấu"; `ORDER BY` dùng collation chậm; thiếu nén response; tìm tên quét toàn bảng |
| MEDIUM | 4 | `unit_types` chưa từng ANALYZE; `/ready` giới hạn đồng thời = 1; truy vấn chuyển đổi không chọn lọc; 1 query `max(id)` cho mỗi request cache-hit |
| LOW | 5 | Thiếu filter `parent_code` cho danh sách quận/huyện; 7 ward có `name_en` không thuần ASCII; `data/v2/wards.json` không sắp theo code; … |

**Lợi ích nhanh nhất:** sửa 1 dòng giới hạn cache (P0) + thêm `COLLATE "C"` vào `ORDER BY` (P0) có thể giảm latency endpoint nặng nhất từ ~56 ms xuống ~1–2 ms mà không đụng schema.

---

## 2. Architecture Audit

### 2.1 Cấu trúc

```
src/
  main.rs, lib.rs, server.rs, logging.rs, config/{env,server}.rs
  middleware/mod.rs            # request-id, rate-limit, in-flight semaphore, body-limit, CORS, security headers, timeout
  response/                    # envelope {success,code,message,data}, ApiError
  modules/
    app_check/                 # /, /health, /ready
    catalog/                   # DÙNG CHUNG: model, query, repository, cache (v1 + v2)
    v1/, v2/                   # handler, service, repository, dto (mỗi bản một module mỏng)
    convert/                   # lookup.sql + service cho /api/cv/*
  bin/                         # vietgeo_api, migrate_database, catalog_data (import/export/validation), postman_sync
  migrations/                  # 0001–0014 (schema + seed)
  data/v1/*.json, data/v2/*.json
  tests/postgres_dataset/      # e2e spin-up PostgreSQL, import, chạy API, so sánh JSON ↔ DB
```

### 2.2 Đánh giá

- **Phân lớp tốt.** Handler → Service → Repository → SQL; `catalog/` là tầng dùng chung được v1/v2 tái sử dụng (không trùng lặp handler giữa hai phiên bản). DTO riêng cho v1/v2 (cây v1 có `districts`, v2 có `wards`).
- **Request/response flow gọn:** `middleware` (request-id → rate-limit → in-flight semaphore → body-limit → CORS → security headers → timeout) → route → service → cache (nếu GET+vn+default) → repository → SQL. `VERIFIED` bằng đọc `src/middleware/mod.rs` + `src/server.rs`.
- **Concurrency hợp lý:** token-bucket rate limiter (`RATE_LIMIT_REQUESTS_PER_SECOND=10`, `BURST=20`), semaphore `HTTP_MAX_IN_FLIGHT=128`, pool `DATABASE_MAX_CONNECTIONS=10`, timeout `HTTP_REQUEST_TIMEOUT_MS=10000`. `VERIFIED` `src/config/server.rs:142-152`.
- **Điểm cần lưu ý:**
  - `/ready` dùng semaphore riêng có dung lượng **1** (`src/middleware/mod.rs:58`): probe đồng thời bị 503 SERVER_BUSY (đã đo: 375/400 request dưới c=8). Kubernetes probe tuần tự nên ít ảnh hưởng, nhưng monitoring ngoài có thể báo giả 503. Xem **M2**.
  - `convert/lookup.sql` là một CTE phức tạp nhúng trong mã — đúng hướng (giữ một nguồn SQL duy nhất), nhưng khó kiểm tra/bảo trì; nên có test plan (đã có e2e). Xem **M3**.

---

## 3. Administrative Data Audit

### 3.1 Quy mô & tính đầy đủ — `VERIFIED`

| Danh mục | Cấp 1 | Cấp 2 | Cấp 3 | Tổng |
|---|---|---|---|---|
| v1 (trước 01/07/2025) | 63 tỉnh/thành | 696 quận/huyện | 10.035 xã/phường/thị trấn | 10.794 |
| v2 (từ 01/07/2025) | 34 tỉnh/thành | 3.321 xã/phường/đặc khu | — | 3.355 |

Các con số khớp công bố chính thức: 63/696/10.035 (trước sáp nhập) và 34/3.321 (sau Nghị quyết 202/2025/QH15; 3.321 = 2.599 xã + 709 phường + 13 đặc khu). `VERIFIED` qua truy vấn đếm trực tiếp + đối chiếu công bố.

### 3.2 Tính nhất quán JSON ↔ DB — `VERIFIED`

So sánh từng dòng của 5 file `data/*.json` (14.149 đơn vị) với export từ database (cùng thứ tự trường, cùng SELECT mà `catalog_data export` dùng): **0 dòng khác biệt** ở mọi trường (`level, code, name, full_name, type, parent_code, slug` + các trường bổ sung v2 `reported_child_count`, `postal_code`, `area_km2`, `reported_population`, `source_citation`). Không trùng mã, không thiếu `parent_code` ở cấp con.

### 3.3 Mã đơn vị hành chính

- PK `(level, code)` + CHECK độ rộng theo cấp → **không trùng mã** trong cùng bảng. `VERIFIED` qua constraints.
- **Mã 5 chữ số được tái sử dụng giữa v1 và v2 với nghĩa khác nhau:** 3.316 mã xã cấp v1 cũng tồn tại ở v2, và **toàn bộ** đều nằm ở một tỉnh khác (0 mã trùng tỉnh; 1.137 trong số đó giữ nguyên tên); 8 mã tỉnh v1 cũng trùng mã với một tỉnh v2 khác (`15,24,44,52,79,80,82,91`). Đây là hệ quả tất yếu của việc gán lại mã sau sáp nhập, **không phải lỗi**, nhưng bắt buộc: không được join v1↔v2 bằng `code`; phải đi qua bảng chuyển đổi. Đề nghị ghi rõ ở README/OpenAPI (hiện đã hàm ý qua hai namespace độc lập).

### 3.4 Chất lượng chuỗi & trường — `VERIFIED`

- 0 dòng thừa/thiếu khoảng trắng đầu-cuối, 0 dòng có 2 khoảng trắng liên tiếp, tên NFC-normalized ở cả hai bảng.
- `full_name = source_label + ' ' + name` nhất quán 100% ở v1; v2 có **1 ngoại lệ** (province `79`): `name = "TP. Hồ Chí Minh"`, `full_name = "Thành phố Hồ Chí Minh"` (tên mang tiền tố "TP." còn full_name dùng nhãn đầy đủ) — có chủ đích, đề nghị giữ nguyên + ghi chú.
- `reported_population`: 1 giá trị NULL (nguồn không cung cấp), 0 giá trị 0. `area_km2`, `postal_code` hợp lệ. `postal_code` **không duy nhất toàn quốc** (lặp giữa các tỉnh) — đúng thực tế nguồn, nhưng cần ghi chú nếu ai dùng làm khóa.

### 3.5 Nghi vấn cần kiểm tra thêm (chưa kết luận là lỗi)

- **7 ward v2 có `name_en` chứa ký tự không thuần ASCII** (dấu nháy U+2019): `Ea H'Leo, Cư M'gar, Ea M'Droh, M'Drắk, Cư M'ta, B'Lao, D'Ran` (các mã 24184, 24280, 24286, 24412, 24436, 24829, 24934). Là địa danh dân tộc thiểu số; `slug` vẫn chuẩn hóa đúng (`ea-hleo`, `mdrak`). Chỉ cần xử lý nếu có consumer yêu cầu `name_en` thuần ASCII.

### 3.6 Chuyển đổi cũ ↔ mới — `VERIFIED`

| Chỉ số | Giá trị |
|---|---|
| Số cạnh (`administrative_conversion_edges`) | 10.632 |
| Mã cũ có ít nhất 1 kế thừa | 10.102 |
| Mã mới có ít nhất 1 tiền thân | 3.355 |
| Cạnh cấp tỉnh (sáp nhập/giữ nguyên) | 63 |
| Cạnh cấp huyện (đảo, tái phân loại) | 5 |
| Ward v1 có 0 kế thừa (gap) | 1 (`12664`, `has_gap`) |
| Ward v2 có 0 tiền thân (mới lập) | 140 |

- Fan-out ward v1: 9.594 → 1 kế thừa, 368 → 2 (tách), 72 → >2, 1 → 0 (gap). Ward v2: 140 ← 0, 3.181 ← ≥1.
- **Không có cạnh nào nối sai cấp** (kiểm tra cặp level old→new đều hợp lệ), **không có unit trong snapshot lệch danh tính với catalog sống** (full_name/province/district khớp 100%). `VERIFIED`.
- 140 ward v2 không có tiền thân → chuyển `new-to-old` trả `targets=[]` (đúng thiết kế cho đơn vị mới lập); đã ghi rõ trong `docs/api/conversion.md`.

---

## 4. Database Audit

### 4.1 Schema — `VERIFIED` (đọc `migrations/0001…0014`)

- 8 bảng dữ liệu: `administrative_units_v1`, `administrative_units_v2`, `unit_types`, `province_details_v2`, `ward_details_v2`, `legal_documents_v2`, `administrative_conversion_units`, `administrative_conversion_edges`, `administrative_conversion_sources`. Chuẩn hóa tốt: bảng đơn vị không chứa dữ liệu phụ (dân số/diện tích/trích dẫn tách bảng), bảng chuyển đổi tách unit/edge/source.
- **PK/unique hợp lý:** `(level, code)` trên cả hai bảng đơn vị; `unit_id` unique cho các bảng chi tiết; FK tới `unit_types.key` và `unit_id`; CHECK độ rộng mã theo cấp. Không có khóa ngoại giữa v1↔v2 (đúng — hai namespace độc lập).
- **Index hiện tại:** `(level, code)` (phục vụ `WHERE level = N` và tra cứu theo mã), PK `id`, index ngược `new_code` cho conversion. Đủ cho truy vấn hiện tại; **thiếu index phủ (covering)** cho các danh sách `ORDER BY code` (xem 4.3).

### 4.2 Vấn đề phát hiện

**DB-1 (MEDIUM) — `unit_types` chưa từng được ANALYZE.** `pg_stats` không có dòng nào cho `unit_types`; `n_dead_tup=15 > n_live_tup=11` (do migration 0008/0012 ghi lại toàn bộ). Hậu quả: planner ước lượng join với `unit_types` **sai 2×** (kế hoạch `rows=5018` trong khi thực tế 10.035) — `VERIFIED` trong EXPLAIN. Ở bảng 11 dòng điều này không làm hỏng lựa chọn plan, nhưng làm sai thống kê. Giải pháp: `ANALYZE unit_types` sau các migration seed (hoặc gọi trong migration).

**DB-2 (LOW) — Collation.** Database dùng locale `English_United States.1252` (libc). Sắp xếp text tốn kém (`strcoll`). Ảnh hưởng trực tiếp tới `ORDER BY` (mục 4.3/6).

**DB-3 (LOW) — Thiếu công cụ quan sát.** `pg_stat_statements`, `pg_trgm`, `unaccent` đều khả dụng nhưng chưa cài. Với quy mô này, `pg_stat_statements` đáng cài nhất (không ảnh hưởng dữ liệu; cần quyền superuser để `CREATE EXTENSION`).

### 4.3 EXPLAIN ANALYZE các truy vấn sản xuất — `VERIFIED` (đọc, không sửa)

Chạy `EXPLAIN (ANALYZE, BUFFERS)` trên bản dựng lại chính xác các câu SQL mà `QueryBuilder` sinh (cùng hằng UPPER_VI/LOWER_VI trích từ mã), trong phiên read-only:

| Truy vấn | Kế hoạch | Thời gian | Ghi chú |
|---|---|---|---|
| v1 tree (vn) | Seq Scan + 2 Hash Join + Sort | **40,7 ms** | ~32 ms là Sort 4 khóa dùng collation mặc định |
| v1 tree (en) | + hàm slug/row | **64,8 ms** | slug PL/pgSQL + CASE label EN |
| v1 wards list (`/api/v1/w/`) | Seq Scan + Hash Join + Sort | **34,2 ms** | Sort `u.code` chiếm ~30 ms |
| v1 wards list, `ORDER BY code COLLATE "C"` | như trên | **8,2 ms** | cùng kết quả, rẻ hơn 4× |
| v1 wards list, index ordered (enable_sort=off) | Index Scan (level,code) + Memoize | **5,9 ms** | không cần sort |
| v2 wards list | Seq Scan + Hash Join + Sort | 9,6 ms | 3.321 dòng |
| v1 name search (`q=ngoc ha`) | Seq Scan 10.794 dòng | **17,7 ms** | `folded()` không dùng được index |
| generation `SELECT max(id)` | Index Only Scan Backward | 0,5–0,7 ms | chạy cho **mỗi** request cache-hit |
| conversion old→new (ward) | nhiều index scan | 0,5–1,2 ms | bình thường |
| conversion new→old (14 tiền thân) | Nested Loop, join tỉnh không chọn lọc | **16,0 ms / 11.215 buffer** | trường hợp xấu nhất |

**Kết luận then chốt:** chi phí lớn nhất là **Sort text dùng collation không phải "C"** trên mã số có độ rộng cố định. Đổi sang `COLLATE "C"` cho kết quả **đúng và nhanh hơn ~4×** (mã toàn chữ số, thứ tự byte = thứ tự số). `VERIFIED` bằng thử nghiệm A/B ở trên.

### 4.4 N+1 / Full Table Scan

- **Không có N+1** ở các endpoint chính (danh sách/cây dùng 1 câu JOIN, không vòng lặp query). `VERIFIED` bằng đọc mã + đếm kế hoạch.
- **Full seq scan có chủ đích:** danh sách/cây phải đọc toàn bộ bảng (đúng bản chất "lấy toàn danh mục"), nên seq scan + sort là hợp lý ở quy mô 3k–11k dòng; vấn đề là sort tốn do collation, không phải do seq scan.
- **Tìm tên (`q=`) luôn seq scan toàn bảng** vì điều kiện `strpos(folded(name), …)` không dùng được index. Ở 11k dòng = ~18 ms; nếu tìm kiếm trở thành traffic chính cần giải pháp riêng (mục 9).

### 4.5 Migration / seed / backup

- 14 migration sạch, có version/checksum (`_sqlx_migrations`). Migration `0014` (chuyển đổi) là file seed **được sinh ra** từ `scripts/build-conversion-migration.py` kèm SHA-256 của workbook nguồn và trích dẫn nghị quyết — tính tái lập và truy xuất nguồn rất tốt.
- API **không** chạy migration khi khởi động (không có `migrate!` trong `server.rs/main.rs/lib.rs`) — migration qua binary `migrate_database` riêng. Đúng thiết kế cho API chỉ đọc.
- Backup/restore: dữ liệu có hai nguồn độc lập (file JSON `data/` + migration seed), nên khôi phục bằng `catalog_data import` hoặc `migrate_database`; không cần cơ chế đặc biệt.

---

## 5. API Audit

### 5.1 Điểm mạnh — `VERIFIED`

- Quy ước endpoint nhất quán: danh sách/cây có `/` cuối, chi tiết không; `GET` cho đọc, `POST` cho chuyển đổi; v1/v2 đối xứng.
- HTTP status đầy đủ và có tài liệu (OpenAPI + docs): `200/400/404/405/413/422/429/500/503/504`.
- Response nhất quán: catalog 200 trả mảng JSON trực tiếp; lỗi trả envelope `{success:false, code, message, data:{errors}}`; mọi phản hồi có `X-Request-ID`; lỗi có `Cache-Control: no-store`; 429/503 có `Retry-After`. `VERIFIED` trong `response/` và `middleware/`.
- Validation chặt: mã đúng độ rộng, `q` ≤ 120 ký tự, cấm ký tự điều khiển, `type`/`sort`/`local`/`level` bảng trắng; body ≤ 16 KB; query lạ/trùng bị từ chối 400. `VERIFIED` `src/modules/catalog/query.rs`.
- Tương thích ngược: v1 đóng băng, v2 độc lập — không phá vỡ consumer cũ. Có test e2e `tests/postgres_dataset/`.

### 5.2 Vấn đề

- **A1 (HIGH — khoảng cách so với yêu cầu):** tìm kiếm "tên **không dấu**" không hoạt động. Hàm `folded()` chỉ **hạ hoa-thường, giữ nguyên dấu** (`translate` ánh xạ chữ hoa→chữ thường có dấu, không bỏ dấu) — `src/modules/catalog/repository.rs:5-6,105-120`. Đo thực tế: `q=đà nẵng` → trả về; `q=da nang` → **mảng rỗng**. Tài liệu hiện ghi "có phân biệt dấu" (`docs/api/openapi.yaml:871`, `docs/api/v1.md:24`), tức hành vi hiện tại **đúng tài liệu nhưng không đáp ứng** mục "tra cứu tên không dấu" mà nghiệp vụ đặt ra. Đây là quyết định sản phẩm: nếu muốn không dấu, phải sửa `folded()` (bỏ dấu) + cập nhật docs/tests.
- **A2 (LOW):** danh sách quận/huyện `/api/v1/d/` **không** nhận filter `parent_code` (chỉ ward list nhận; `src/modules/catalog/query.rs:41`). Không có cách liệt kê "quận/huyện của một tỉnh" trực tiếp (phải dùng cây hoặc `q`). Bất đối xứng nhỏ, không phá vỡ gì.
- **A3 (thông tin):** trường `type` trả về **nhãn tiếng Việt** (`Phường`) nhưng filter `type=` nhận **khóa kỹ thuật** (`ward`). Đã ghi trong OpenAPI; cần đảm bảo frontend đọc đúng quy ước.
- **A4 (LOW):** không có nén response (xem 6.4). `VERIFIED` — không có `CompressionLayer` trong `server.rs`/`Cargo.toml`.

---

## 6. Performance Audit

### 6.1 Môi trường đo

Máy dev Windows 10 x64, 16 core, PostgreSQL bản địa (pool 10), bản build **release** (`cargo build --release`), client Rust keep-alive tự viết chạy cùng máy (không qua mạng). **Số liệu là của môi trường dev, không phải production Linux; dùng để so sánh tương đối và tìm điểm nóng, không phải SLA.**

### 6.2 Latency ma trận (c=8, n=400, warmup=50; cache bật) — `VERIFIED`

| Endpoint | p50 (ms) | p95 | p99 | rps | Body (B) | Ghi chú |
|---|---|---|---|---|---|---|
| `/health` | 0,17 | 0,25 | 0,29 | 15.212 | 437 | không đụng DB |
| `/` | 0,18 | 1,52 | 54,3 | 4.269 | 416 | |
| **`/api/v1/`** | **446,4** | **450** | **1.643** | **8,7** | **1.113.338** | **không cache; điểm nóng #1** |
| `/api/v1/?local=en` | 104,9 | 126,4 | 138,6 | 37 | 1.099.867 | không cache, +slug/hàng |
| `/api/v1/p/` | 1,42 | 1,69 | 1,83 | 2.560 | 6.816 | |
| `/api/v1/p/01` | 0,74 | 0,91 | 0,98 | 4.558 | 442 | |
| `/api/v1/d/` | 3,69 | 4,58 | 5,12 | 1.024 | 73.674 | |
| `/api/v1/d/001` | 0,81 | 1,02 | 1,16 | 4.430 | 431 | |
| `/api/v1/w/` | 3,96 | 5,00 | 5,55 | 854 | 1.025.672 | cache hit |
| `/api/v1/w/00001` | 0,82 | 0,98 | 1,07 | 4.428 | 440 | |
| `/api/v1/w/?parent_code=01` | 5,64 | 6,87 | 7,66 | 657 | 55.275 | |
| `/api/v1/w/?type=ward` | 13,1 | 17,1 | 19,5 | 291 | 187.619 | không cache |
| `/api/v1/w/?q=tho` | **24,2** | 27,5 | 30,7 | 162 | 636 | seq scan 11k dòng |
| `/api/v1/w/?sort=name` | **50,2** | 67,2 | 71,6 | 76 | 1.025.672 | sort name + 1 MB |
| `/api/v2/` | 1,67 | 2,23 | 2,39 | 1.918 | 343.462 | cache hit |
| `/api/v2/?local=en` | 30,7 | 37,5 | 40,1 | 125 | 340.286 | không cache, +slug/hàng |
| `/api/v2/p/` | 1,40 | 1,80 | 2,04 | 2.661 | 3.872 | |
| `/api/v2/p/01` | 0,84 | 0,99 | 1,09 | 4.074 | 442 | |
| `/api/v2/w/` | 2,02 | 2,46 | 2,77 | 1.909 | 339.585 | cache hit |
| `/api/v2/w/00008` | 0,79 | 0,94 | 1,09 | 4.410 | 442 | |
| `/api/v2/w/?q=tho` | 5,60 | 6,90 | 7,61 | 680 | 539 | seq scan 3,4k dòng |
| `POST /api/cv/old-to-new` | 1,97 | 2,29 | 2,53 | 1.541 | 833 | |
| `POST /api/cv/new-to-old` | 2,97 | 3,61 | 3,84 | 1.289 | 5.359 | 14 tiền thân |

### 6.3 Điểm nóng #1: cây v1 không được cache

`/api/v1/` trả 1.113.338 byte. Trần cache là **1 MiB** (`body.0.len() <= 1024 * 1024`, `src/modules/catalog/cache.rs:134`), nên phản hồi này **luôn bị loại khỏi cache** và mỗi request phải chạy lại: query tree (40 ms sort collation) + build cây + serialize 1,1 MB.

Bằng chứng trực tiếp: bật cache (TTL=300) và tắt cache (TTL=0) cho kết quả **giống hệt** (56,0 ms vs 56,8 ms ở c=1), trong khi `/api/v2/` giảm 16,1→1,7 ms và `/api/v1/w/` giảm 48,7→4,0 ms nhờ cache. `VERIFIED`.

Scaling dưới tải (cây v1, cache bật nhưng vô tác dụng):

| Concurrency | p50 | rps |
|---|---|---|
| 1 | 56 ms | 17,1 |
| 4 | 220 ms | 15,8 |
| 8 | 442 ms | 13,9 |

Latency tăng gần tuyến tính theo concurrency → endpoint bão hòa CPU/DB ở tải thấp.

### 6.4 Các điểm quan trọng khác

- **Số query DB mỗi request:** cache-hit vẫn chạy **1 query** `SELECT max(id)` (generation) trước khi đọc cache — `cache.rs:118`. Đây là sàn ~0,5 ms của mọi endpoint cache-hit (`/api/v2/w/` p50 = 482 µs khớp đúng EXPLAIN 0,5 ms). Chi tiết/danh sách có filter không cache = 1 query; tree không cache = 2 query.
- **Thiếu nén response:** 1,11 MB (cây v1) và 1,03 MB (wards v1) gửi nguyên. `gzip`/`brotli` có thể giảm ~90% băng thông (JSON text nén rất tốt), đặc biệt có lợi cho frontend/mạng yếu; đổi lại tốn CPU nén.
- **Throughput giới hạn bởi serialize ở tải cao:** `/api/v2/w/` (340 KB, cache-hit): rps 1.908 (c=1) → 2.963 (c=8) → 1.577 (c=32) → 980 (c=64). Đỉnh ~3k rps rồi giảm — CPU-bound khâu nối/serialize response.
- **Rate limit mặc định hoạt động đúng:** 10 rps/burst 20 → 20 request 200 rồi 40 request 429 (có `Retry-After`). `VERIFIED`.
- **Bộ nhớ:** tiến trình API working set ~14–28 MB, cực gọn. Không có vấn đề rò rỉ/`OOM` ở quy mô hiện tại.

---

## 7. Security & Reliability Audit

- **Chỉ đọc:** không có endpoint ghi/import/migrate qua HTTP; migration qua binary riêng. `VERIFIED` (không có `migrate!` ở server).
- **SQL injection:** toàn bộ giá trị đầu vào qua `push_bind` (bind parameter); không nối giá trị người dùng vào SQL; tên cột/tên bảng là hằng số nội bộ. Không có véc-tơ injection. `VERIFIED` bằng đọc mã + rà soát toàn bộ `QueryBuilder`.
- **Validation + giới hạn:** mã đúng khuôn, `q` ≤ 120 ký tự cấm control char, body ≤ 16.384 B, `MAX_QUERY_LENGTH`, pool acquire timeout 5s, request timeout 10s, `max_in_flight=128`. `VERIFIED` `config/server.rs` + `catalog/query.rs`.
- **CORS:** mặc định rỗng (từ chối mọi origin ngoài); chỉ mở qua `CORS_ALLOWED_ORIGINS`. Security headers đầy đủ (`X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`, `CSP`). `VERIFIED` `middleware/mod.rs`.
- **Quan sát:** request-id sinh phía server (không tin header client), access log ghi latency/status; log xoay vòng (10 MB × 10 file). Tốt.
- **Secrets:** `.env` bị gitignore (không tracked); chỉ có `*.env.example` mẫu trong repo. Không tìm thấy giá trị bí mật trong lịch sử git (chỉ có tên biến `POSTMAN_API_KEY` được nhắc trong docs/scripts). `VERIFIED`.
- **Reliability:**
  - `/ready` thực sự kiểm tra DB (khác `/health` chỉ trả `ok`), có timeout 1s → 503 khi DB chưa sẵn sàng. Tốt.
  - Cache **không** trả dữ liệu cũ: kiểm tra `generation` (`max(id)`) mỗi request, lỗi load không ghi đè bản cache cũ, có TTL. Thiết kế đúng (xem `cache.rs` tests).
  - Khuyến nghị: nếu chạy sau reverse proxy, cấu hình `TRUSTED_PROXY_CIDRS` để `X-Forwarded-For` đúng (rate-limit theo IP); hiện mặc định rỗng = chỉ tin socket peer.

---

## 8. Issues & Findings

Quy ước cột: `File/Vị trí` = dẫn chứng; `Độ khó` = 1 (vài dòng) → 5 (cần thiết kế lại + migration dữ liệu).

| # | Mức | Tên | File & vị trí | Bằng chứng | Nguyên nhân | Hậu quả nếu không xử lý | Giải pháp | Độ khó |
|---|---|---|---|---|---|---|---|---|
| C1 | CRITICAL | Cây v1 (1,11 MB) không được cache | `src/modules/catalog/cache.rs:134` | cache-on = cache-off = 56 ms; body 1.113.338 > 1.048.576 | Trần cache 1 MiB | Endpoint nặng nhất chạy lại 2 query + sort + serialize mỗi request; ~14 rps, latency tuyến tính theo tải | Nâng/loại bỏ trần (hoặc cache bytes đã nén) | 1 |
| H1 | HIGH | Không hỗ trợ tìm "tên không dấu" | `src/modules/catalog/repository.rs:5-6,105-131` | `q=da nang`→`[]`; `q=đà nẵng`→match | `folded()` chỉ hạ hoa/thường, giữ dấu; needle không bỏ dấu | Không đáp ứng tra cứu không dấu; UX kém cho người gõ không dấu | Bỏ dấu trong `folded()` (translate → ASCII) + cập nhật docs/tests | 2 |
| H2 | HIGH | `ORDER BY code` dùng collation chậm | `src/modules/catalog/repository.rs:96-102` | EXPLAIN: sort 30/34 ms; `COLLATE "C"`→8,2 ms; index→5,9 ms | Collation mặc định (strcoll) cho mã số | Mỗi danh sách lớn tốn ~26 ms không cần thiết | `ORDER BY … COLLATE "C"` (+ index phủ) | 1 |
| H3 | HIGH | Thiếu nén response | `src/server.rs`, `Cargo.toml` (không có CompressionLayer) | 1,11 MB + 1,03 MB gửi nguyên | Không cấu hình compression | Tốn băng thông; chậm với frontend/mạng yếu | Thêm `tower-http` `CompressionLayer` (gzip/brotli) | 2 |
| H4 | HIGH | Tìm tên (`q=`) luôn seq scan toàn bảng | `repository.rs:122-131` (strpos + folded) | EXPLAIN 17,7 ms/11k dòng; không dùng index | Điều kiện biến đổi cột không sargable | Tìm kiếm nhiều → DB bão hòa sớm | Cột `name_folded` + index, hoặc pg_trgm, hoặc cache kết quả tìm | 3 |
| M1 | MEDIUM | `unit_types` chưa ANALYZE → ước lượng sai 2× | `pg_stats` rỗng; plan `rows=5018` vs 10.035 | EXPLAIN | Migration ghi lại bảng nhưng không analyze | Plan phụ không tối ưu (hiện nhẹ) | `ANALYZE unit_types` sau seed | 1 |
| M2 | MEDIUM | `/ready` giới hạn đồng thời = 1 | `src/middleware/mod.rs:58` | 375/400 request 503 dưới c=8 | Semaphore(1) cho probe | Monitoring đồng thời báo giả 503 | Tăng lên 2–4 hoặc chỉ giới hạn theo rate-limit | 1 |
| M3 | MEDIUM | Truy vấn chuyển đổi join tỉnh không chọn lọc | `src/modules/convert/lookup.sql` | EXPLAIN: new-to-old 14 tiền thân = 16 ms / 11.215 buffer | Join `p.code = CASE…` không phải equality → planner quét 97 tỉnh × 15 | Chỉ nặng ở conversion tần suất cao; hiện 1–3 ms | Giải quyết province_code trước rồi join equality (cần đo lại — thử nghiệm sơ bộ chưa cải thiện) | 4 |
| M4 | MEDIUM | 1 query `max(id)` cho mỗi cache-hit | `src/modules/catalog/cache.rs:118` | p50 cache-hit 482 µs = đúng EXPLAIN 0,5 ms | Kiểm tra generation mỗi request | Sàn ~0,5 ms cho mọi endpoint cache-hit | Cache giá trị generation ngắn hạn (hoặc chấp nhận) | 2 |
| L1 | LOW | Thiếu filter `parent_code` cho danh sách quận/huyện | `src/modules/catalog/query.rs:41` | `/api/v1/d/?parent_code=01`→400 | Chỉ ward level nhận parent_code | Không liệt kê trực tiếp quận/huyện của tỉnh | Cho phép parent_code ở level 2 | 2 |
| L2 | LOW | 7 ward v2 `name_en` không thuần ASCII | `administrative_units_v2` | 24184,24280,24286,24412,24436,24829,24934 | Địa danh dân tộc thiểu số (U+2019) | Chỉ ảnh hưởng nếu cần ASCII thuần | Giữ nguyên + ghi chú, hoặc normalize `'` | 1 |
| L3 | LOW | `data/v2/wards.json` không sắp theo code | `data/v2/wards.json` | export CLI sắp theo code ≠ file nguồn | Thứ tự file nguồn | Re-export không byte-identical với file nguồn | Sắp lại file hoặc bỏ qua | 1 |
| L4 | LOW | `postal_code` lặp giữa các tỉnh | `ward_details_v2` | nhiều mã chia sẻ | Nguồn không duy nhất toàn quốc | Nhầm lẫn nếu dùng làm khóa | Ghi chú trong docs | 1 |

---

## 9. Optimization Proposals

Mỗi đề xuất: Vấn đề → Nguyên nhân → Giải pháp → Lợi ích dự kiến → Rủi ro → Ưu tiên.

### P0-1. Cho phép cache cây v1 (nâng trần cache) — CRITICAL
- **Vấn đề:** `/api/v1/` (1,11 MB) không cache, 56 ms/request, scale tuyến tính.
- **Nguyên nhân:** trần cache `body.0.len() <= 1024*1024` (`cache.rs:134`) thấp hơn payload cây v1 ~65 KB.
- **Giải pháp:** nâng trần (ví dụ 8 MiB) hoặc bỏ trần (bộ nhớ thừa là không đáng kể: vài slot × vài MB). Tùy chọn tốt hơn về lâu dài: cache **bytes đã nén** (xem P0-3).
- **Lợi ích:** 56 ms → ~1 ms (Bytes clone + write); throughput tăng hàng chục lần; hết scale tuyến tính.
- **Rủi ro:** +~1–2 MB RAM/slot (không đáng kể); không đổi dữ liệu.
- **Ưu tiên:** thực hiện ngay.

### P0-2. `COLLATE "C"` cho `ORDER BY` mã — HIGH
- **Vấn đề:** sort mã số tốn ~26 ms do collation libc.
- **Nguyên nhân:** `repository.rs:96-102` push `ORDER BY u.code` (và 4 khóa sort của tree) không ép collation.
- **Giải pháp:** `ORDER BY u.code COLLATE "C"` (và các khóa text của tree). Mã toàn chữ số, độ rộng cố định (CHECK) → thứ tự byte = thứ tự số = thứ tự mong muốn. `VERIFIED`: 34,2→8,2 ms.
- **Lợi ích:** ~4× nhanh hơn cho mọi danh sách lớn; có thể kèm index phủ để xuống ~6 ms.
- **Rủi ro:** thấp; cần giữ đúng độ rộng mã (đã có CHECK); không đổi kết quả.
- **Ưu tiên:** thực hiện ngay (cùng P0-1).

### P0-3. Nén response (gzip/brotli) — HIGH
- **Vấn đề:** 1,11 MB + 1,03 MB gửi nguyên; không có compression.
- **Giải pháp:** thêm `tower-http` `CompressionLayer` (gzip mặc định, brotli tùy chọn), bật khi `Accept-Encoding` cho phép.
- **Lợi ích:** payload dây ~giảm 85–90% (JSON text); giảm latency mạng; đặc biệt có lợi cho frontend.
- **Rủi ro:** tốn CPU nén (đàm phán theo header; có thể bỏ qua cho client không gửi `Accept-Encoding`). Cân nhắc kết hợp cache bytes nén để tránh nén lặp.
- **Ưu tiên:** sớm (nếu consumer là trình duyệt/app qua mạng công cộng).

### P1-1. Bỏ dấu trong tìm kiếm (nếu nghiệp vụ yêu cầu "không dấu") — HIGH
- **Vấn đề:** tra cứu không dấu không hoạt động (H1).
- **Giải pháp:** mở rộng `folded()` thành bỏ dấu thật sự (ví dụ `translate(name, 'àáảãạ…', 'aaaaa…')`), và bỏ dấu cả needle trước khi bind; cập nhật `docs` + test.
- **Lợi ích:** đáp ứng tra cứu không dấu; UX khớp yêu cầu.
- **Rủi ro:** **thay đổi hành vi API** (hiện "có phân biệt dấu" được ghi trong docs) — cần chấp thuận sản phẩm; có thể làm nhiều kết quả hơn (giảm độ chính xác khi tên gần giống).
- **Ưu tiên:** sau khi có quyết định sản phẩm.

### P1-2. Index phủ cho danh sách mặc định — HIGH
- **Vấn đề:** `WHERE level = N ORDER BY code` làm seq scan + sort.
- **Giải pháp:** index phủ `(level, code) INCLUDE (name, full_name, type, slug)` (và cho v2 tương tự) → index-only scan có thứ tự, không sort, không heap fetch.
- **Lợi ích:** danh sách mặc định ~5,9 ms (đã đo bằng cách ép index); giảm cả buffer.
- **Rủi ro:** tăng ~1–2 MB index; cần migration (CONCURRENTLY). Không đổi dữ liệu.
- **Ưu tiên:** P1 (kết hợp P0-2; riêng index là tùy chọn nếu P0-2 đã đủ).

### P2-1. ANALYZE sau seed — MEDIUM
- **Giải pháp:** gọi `ANALYZE unit_types` (và các bảng nhỏ) ở cuối migration seed. Lợi ích: planner ước lượng đúng; rủi ro gần như bằng 0.

### P2-2. Tăng giới hạn đồng thời `/ready` — MEDIUM
- **Giải pháp:** `Semaphore::new(2..4)` cho `ready_in_flight`, hoặc bỏ semaphore riêng và chỉ dựa rate-limit. Lợi ích: probe đồng thời không bị 503 giả.

### P2-3. Cài `pg_stat_statements` — LOW/MEDIUM
- **Giải pháp:** `CREATE EXTENSION pg_stat_statements` (cần superuser, không đổi dữ liệu). Lợi ích: quan sát query thực tế ở production (thay cho việc tự tái dựng SQL như trong audit này).

### P2-4. Tối ưu SQL chuyển đổi — MEDIUM (điều kiện)
- **Vấn đề:** worst-case new-to-old (14 tiền thân) 16 ms/11k buffer do join tỉnh không chọn lọc.
- **Giải pháp:** giải quyết `province_code` thành cột/CTE trước rồi join `p` bằng equality. **Lưu ý trung thực:** thử nghiệm sơ bộ của tôi (tách CTE `resolved`) **chưa cải thiện** và còn làm chậm — cần thiết kế lại và đo trên dữ liệu thật; chỉ làm khi conversion có tần suất cao (hiện 1–3 ms là chấp nhận được).

### Không khuyến nghị máy móc
- **Redis:** không cần. Danh mục nhỏ (3k–11k dòng), ít thay đổi, cache in-memory theo tiến trình đã đủ; Redis chỉ thêm một dịch vụ vận hành. Chỉ cân nhắc khi chạy **nhiều instance** và muốn cache nhất quán/giảm tải DB khi scale ngang.
- **Pagination:** không cần. Đây là API "lấy toàn danh mục"; phân trang làm phức tạp consumer mà không giảm tải đáng kể (dữ liệu vẫn phải đọc/quét). Nếu có endpoint trả >1 MB thì ưu tiên nén + cache, không phải phân trang.

---

## 10. Database Improvement Proposals

| # | Thay đổi | Lý do | Rủi ro | Ưu tiên |
|---|---|---|---|---|
| D-1 | `ANALYZE unit_types` (và bảng nhỏ) sau seed | Sửa ước lượng planner sai 2× (M1) | 0 | P2 |
| D-2 | Index phủ `(level, code) INCLUDE (name, full_name, type, slug)` cho `administrative_units_v1`, `_v2` | Tránh seq scan + sort cho danh sách mặc định (H2/H4) | +dung lượng index; migration `CONCURRENTLY` | P1 |
| D-3 | Cân nhắc cột `name_folded` (không dấu) + index, **nếu** áp dụng P1-1 | Cho phép tìm không dấu dùng index thay vì `strpos(folded(...))` quét bảng | Thêm cột + backfill; phải đồng bộ khi cập nhật dữ liệu | P1 (điều kiện) |
| D-4 | Cài `pg_stat_statements` | Quan sát query thực tế | Cần superuser; không đổi dữ liệu | P2 |
| D-5 | Đảm bảo `lc_collate='C'`/`C.UTF-8` khi `initdb` ở production (nếu tạo lại) | Giảm chi phí sort text toàn cục | Chỉ áp dụng khi tạo DB mới (không migrate trực tiếp DB đang chạy) | P2 (dài hạn) |

**Không thay đổi:** thiết kế chuẩn hóa hiện tại (tách bảng chi tiết, tách conversion) là hợp lý; không cần denormalize. Không cần FK v1↔v2. Không cần đổi kiểu dữ liệu (mã để `text` giữ số 0 đầu là đúng).

---

## 11. Benchmark Results

**Phương pháp:** client Rust HTTP/1.1 keep-alive tự viết (không phụ thuộc tool ngoài), chạy cùng máy với server release và PostgreSQL. Mỗi phép đo ghi p50/p95/p99/avg/max, rps, kích thước body, phân bố status. Warmup riêng để đo cache-hit. **Giới hạn:** cùng host (không có RTT mạng thật), máy Windows dev 16 core, single-node; không đại diện production Linux; không chạy tải lớn lên production.

### 11.1 Latency (bảng đầy đủ ở mục 6.2)

Tóm tắt điểm nóng: `/api/v1/` 446 ms @ c=8 (không cache), `/api/v1/?local=en` 105 ms, `/api/v1/w/?sort=name` 50 ms, `/api/v1/w/?q=` 24 ms. Endpoint cache-hit thường 0,8–5,6 ms.

### 11.2 Cache on/off (c=1, n=100) — `VERIFIED`

| Endpoint | Cache on (p50) | Cache off (p50) | Tiết kiệm |
|---|---|---|---|
| `/api/v1/` | 56,0 ms | 56,8 ms | **0 (bị loại khỏi cache)** |
| `/api/v1/w/` | 4,0 ms | 48,7 ms | 12× |
| `/api/v2/` | 1,7 ms | 16,1 ms | 9,6× |
| `/api/v2/w/` | 2,0 ms | 15,9 ms | 7,9× |
| `/api/v1/d/` | 3,7 ms | 2,6 ms | — (cache không có lợi cho tập nhỏ, thêm chi phí generation) |

### 11.3 Throughput theo concurrency — `VERIFIED`

| Endpoint | c=1 | c=8 | c=32 | c=64 |
|---|---|---|---|---|
| `/api/v2/w/` (340 KB, cache) | 1.908 rps | 2.963 rps | 1.577 rps | 980 rps |
| `/api/v1/w/?parent_code=01` (55 KB) | — | 1.010 rps | 578 rps | — |
| `/api/v1/` (1,1 MB, no cache) | 17,1 rps | 13,9 rps | — | — |

### 11.4 EXPLAIN ANALYZE (bảng đầy đủ ở mục 4.3)

Điểm chính: sort collation = 30/34 ms (v1 wards), giảm còn 8,2 ms với `COLLATE "C"`, 5,9 ms với index ordered. Generation query 0,5 ms. Conversion worst-case 16 ms.

### 11.5 Rate limit — `VERIFIED`

Mặc định (10 rps, burst 20): 20 × 200, rồi 40 × 429 (`Retry-After`). Đúng thiết kế.

### 11.6 Tài nguyên — `VERIFIED`

API process: working set ~14–28 MB, đỉnh ~50 MB; 24 threads (tokio multi-thread). Không phát hiện rò rỉ bộ nhớ. CPU của DB là thành phần chiếm nhiều nhất ở các truy vấn sort.

---

## 12. Implementation Roadmap

**Nguyên tắc:** thay đổi từng nhóm nhỏ, đo trước/sau; không đụng nhiều thành phần cùng lúc.

### Giai đoạn 1 — Hiệu năng tức thời, không đổi schema (1–2 ngày)
1. **P0-1:** nâng trần cache (hoặc cache bytes nén) → cây v1 được cache. *Đo lại:* `/api/v1/` kỳ vọng ~1–2 ms.
2. **P0-2:** `COLLATE "C"` cho `ORDER BY` (list + tree). *Đo lại:* danh sách lớn 34→8 ms, cây en giảm tương ứng.
3. **P0-3:** thêm `CompressionLayer`. *Đo lại:* kích thước wire.
4. **P2-2:** tăng giới hạn đồng thời `/ready`.
5. Chạy lại bộ benchmark ở mục 11 để xác nhận.

### Giai đoạn 2 — Schema & dữ liệu (tuần 1–2)
6. **D-2:** index phủ `(level, code) INCLUDE (…)` (migration `CONCURRENTLY`).
7. **D-1/P2-1:** `ANALYZE unit_types` sau seed.
8. **D-4:** cài `pg_stat_statements` để có baseline production.
9. *(Nếu quyết định)* **H1/P1-1:** bỏ dấu trong tìm kiếm + cột `name_folded` + index (D-3) + cập nhật docs/tests.

### Giai đoạn 3 — Tinh chỉnh có điều kiện (khi có traffic thực tế)
10. **M3/P2-4:** tối ưu SQL chuyển đổi nếu conversion tần suất cao (đo lại trước/sau; thiết kế lại từ đầu, không dùng thử nghiệm sơ bộ).
11. **P2-3/M4:** cache generation ngắn hạn nếu muốn bỏ sàn 0,5 ms.
12. Cân nhắc scale ngang (nhiều instance + LB) — chỉ khi throughput đo được vượt ngưỡng một instance; lúc đó mới đánh giá lại Redis.

---

## 13. Final Recommendations

1. **Làm ngay (P0):** nâng trần cache cây v1 + `COLLATE "C"` cho `ORDER BY`. Đây là hai thay đổi **một-dòng**, không đổi schema/dữ liệu, mang lại cải thiện lớn nhất (~56 ms → ~1–2 ms cho endpoint nặng nhất, ~4× cho các danh sách lớn).
2. **Sớm (P1):** nén response; index phủ; `ANALYZE unit_types`.
3. **Cần quyết định sản phẩm (H1):** tìm "không dấu" — hiện hành vi đúng tài liệu nhưng không đáp ứng yêu cầu tra cứu không dấu. Chỉ triển khai khi có chấp thuận (vì nó thay đổi hành vi API được ghi trong docs).
4. **Dữ liệu:** không có lỗi dữ liệu cần sửa. Toàn bộ danh mục và đồ thị chuyển đổi đầy đủ, nhất quán, có nguồn. Các nghi vấn còn lại là cấp thấp (ASCII `name_en`, `postal_code` không duy nhất) — chỉ cần ghi chú.
5. **Không cần:** Redis, pagination, thay đổi schema lớn ở quy mô hiện tại.

---

## Phụ lục — Giới hạn đo và các mục chưa kiểm chứng

- Chưa đo được latency/throughput trên môi trường production (Linux/Docker); số liệu trên là máy dev Windows, dùng để so sánh tương đối và định vị điểm nóng.
- Chưa đo được P50/P95/P99 ở điều kiện mạng thật, nhiều instance, hoặc khi pool 10 connection bị bão hòa bởi traffic mixed >10 query đồng thời (môi trường đo dùng DB local và tải chủ yếu là cache-hit).
- Chưa chạy benchmark tải lớn trên production (tuân thủ yêu cầu).
- Đề xuất tối ưu SQL chuyển đổi (M3) mới ở mức giả thuyết: thử nghiệm sơ bộ chưa cho kết quả tốt hơn, cần thiết kế lại và đo lại trước khi triển khai.
- Toàn bộ truy vấn EXPLAIN được thực hiện trong phiên `default_transaction_read_only=on`, không có bất kỳ thay đổi nào lên schema hay dữ liệu.
