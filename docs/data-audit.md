# Kiểm kê dữ liệu địa giới hành chính

## Số lượng bản ghi

| Danh mục | Loại | Trước | Sau |
|---|---|---:|---:|
| V1 | Cấp tỉnh (57 tỉnh, 6 thành phố) | 63 | 63 |
| V1 | Cấp huyện (508 huyện, 49 quận, 52 thị xã, 85 thành phố thuộc tỉnh, 2 thành phố thuộc TP trực thuộc TW) | 696 | 696 |
| V1 | Cấp xã (7.692 xã, 1.726 phường, 617 thị trấn) | 10.035 | 10.035 |
| V2 | Cấp tỉnh (25 tỉnh, 9 thành phố) | 34 | 34 |
| V2 | Cấp xã (2.599 xã, 709 phường, 13 đặc khu) | 3.321 | 3.321 |
| **Tổng theo danh mục** | | **14.149** | **14.149** |

Trước chuẩn hóa có 17.504 dòng đơn vị trong các tệp JSON do v2 tồn tại dưới hai bản (nguồn gốc và bản xuất). Sau chuẩn hóa có 14.149 dòng vật lý. Không mất mã đơn vị ở bất kỳ cấp nào. Mã là chuỗi ASCII rộng 2/3/5 chữ số theo cấp, giữ số `0` đầu.

## Nguồn và kết quả đối chiếu

- V2: đối chiếu đủ 34 tỉnh, 3.321 wards với [Địa Chỉ Việt, CC BY 4.0](https://diachiviet.com/du-lieu-mo/) tại commit [`17bc7dd`](https://github.com/HuyChuong/vietnam-administrative-units/tree/17bc7dd44aa71b1aff671664c6ccb2bd21ed5e32/data). Không phát hiện khác biệt trong mã, tên, loại, cha, mã bưu chính, diện tích, dân số hoặc trích dẫn ở các trường nguồn đã nhập. Ngày dựng: 02/11/2026; mốc bao phủ của nguồn: 20/09/2026. Đây là đối chiếu với nguồn dự án dùng, không phải xác nhận độc lập từng văn bản pháp luật.
- Trước migration, PostgreSQL khớp từng dòng với 10.794 đơn vị v1 và 3.355 đơn vị v2 đang phục vụ, kể cả 34 trích dẫn văn bản khác nhau. Bản xuất v2 cũ khớp với dữ liệu nhập sau quy đổi các kiểu tương ứng.
- Không có dòng trùng, mã trùng trong cùng cấp, mã thiếu/sai độ rộng, cha mồ côi hoặc số xã/phường theo tỉnh v2 bị lệch. V1 có 6 nhóm tên riêng cấp huyện và 18 nhóm tên riêng cấp xã trùng trong cùng cha nhưng khác loại và `full_name`; giữ nguyên, không dùng tên riêng làm khóa.
- Tên tỉnh `79` là `TP. Hồ Chí Minh`, `full_name` là `Thành phố Hồ Chí Minh` trong cả dữ liệu cũ và nguồn v2 đã đối chiếu; giữ nguyên vì quy tắc loại tiền tố mới áp dụng cho wards.

## Chuẩn hóa và tệp JSON

| Tệp | Kết quả |
|---|---|
| `data/v1/provinces.json`, `data/v1/districts.json`, `data/v1/wards.json` | Khớp schema nhập v1; giữ nguyên trường, nội dung và quan hệ. |
| `data/v2/provinces.json` | Nguồn chuẩn v2, 34 dòng; giữ tên, mã, loại và số wards báo cáo. |
| `data/v2/wards.json` | Nguồn chuẩn v2, 3.321 dòng. Tách đúng một tiền tố đã kiểm tra theo loại: `Phường`, `Xã` hoặc `Đặc khu`; giữ nguyên toàn bộ tên nguồn trong `full_name`. |
| `data/v2/manifest.json` | Chỉ ghi xuất xứ, giấy phép và ngày của nguồn; không tham gia nhập liệu. |
| `data/provinces.json`, `data/wards.json`, `data/manifest.json` | Gộp vào nguồn chuẩn dưới `data/v2/`; bỏ bản sao và metadata định danh bản dữ liệu. |
| `package.json` | Manifest lệnh dự án, không chứa bản ghi địa giới; cập nhật lệnh nạp danh mục. |

Tệp ward v2 giữ `type` và `parent_code` để nhập dữ liệu và thiết lập quan hệ. Bỏ `parent_full_name` vì 3.321/3.321 dòng khớp với tên tỉnh tham chiếu. `area_km2` là số JSON. Nguồn để trống dân số của `20333` (Đặc khu Hoàng Sa); lưu `null`, không gán `0` hay suy đoán. Giữ đủ mã bưu chính, diện tích, dân số nguồn và trích dẫn trong các hồ sơ PostgreSQL, dù không trả `profile` trong API.

Ví dụ đã đối chiếu: `00004` → `Ba Đình` / `Phường Ba Đình`; `20333` → `Hoàng Sa` / `Đặc khu Hoàng Sa`.

## Xác nhận sau migration

Đã tạo và phục hồi thử bản sao lưu PostgreSQL trước khi chạy migration `0006` trên database local. Sau migration, xuất và đối chiếu từng trường của cả 14.149 đơn vị với JSON chuẩn: **0 sai lệch**. Còn đủ 34 hồ sơ tỉnh, 3.321 hồ sơ cấp xã và 34 trích dẫn; không có ward mồ côi hoặc thiếu `full_name`. Có 994 mã ward v2 bắt đầu bằng `0`, được giữ nguyên dưới dạng chuỗi. Truy vấn chi tiết ward `00004` dùng chỉ mục duy nhất `(level, code)`.

Bộ acceptance kiểm tra cả DB trống và DB từ migration `0005`, tính nguyên tử khi migration/import lỗi, ràng buộc khóa và dữ liệu, cùng toàn bộ 12 endpoint v1/v2.
