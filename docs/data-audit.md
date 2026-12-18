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

## Đối chiếu v2 với Cục Thống kê

- Danh mục [Đơn vị hành chính của Cục Thống kê](https://danhmuchanhchinh.nso.gov.vn/Default.aspx), tra cứu ngày 14/12/2026: khớp mã, loại và tên đầy đủ của 34 đơn vị cấp tỉnh; khớp mã, loại và tỉnh trực thuộc của 3.321 đơn vị cấp xã. Số đơn vị cấp xã của từng tỉnh cũng khớp.
- Đồng bộ cách viết tên của 25 đơn vị cấp xã theo danh mục tra cứu (ví dụ `00922` → `Xã Thuận Hoà`, `24184` → `Xã Ea H’Leo`). Chuẩn hóa khoảng trắng, Unicode NFC và viết hoa danh xưng đầu tên. Đây là đối chiếu cách viết, không phải đổi tên pháp lý; không đổi mã, loại hay tỉnh trực thuộc.
- Bổ sung [388/NQ-UBTVQH16](https://vanban.chinhphu.vn/?docid=219223&pageid=27160) cho 12 phường ở Bắc Ninh và [237/NQ-UBTVQH16](https://vanban.chinhphu.vn/?classid=2&docid=217876&pageid=27160) cho 10 phường ở Đồng Nai. `source_citation` ghi nghị quyết thành lập phường hiện hành trước, rồi giữ nghị quyết năm 2025 từ nguồn ban đầu sau dấu chấm phẩy. Mã bưu chính, diện tích và dân số báo cáo vẫn lấy từ Địa Chỉ Việt; không coi đó là số liệu điều tra mới.
- Chưa áp dụng [62/2026/QH16 và 478/NQ-UBTVQH16](https://xaydungchinhsach.chinhphu.vn/dieu-chinh-dia-gioi-don-vi-hanh-chinh-cap-tinh-cap-xa-119261126224954866.htm) về điều chỉnh một phần địa giới Hà Nội–Phú Thọ, có hiệu lực từ 01/01/2027. V1 vẫn là danh mục lịch sử trước 01/07/2025.

## Nguồn và kết quả đối chiếu ban đầu

- V2: đối chiếu đủ 34 tỉnh, 3.321 wards với [Địa Chỉ Việt, CC BY 4.0](https://diachiviet.com/du-lieu-mo/) tại commit [`17bc7dd`](https://github.com/HuyChuong/vietnam-administrative-units/tree/17bc7dd44aa71b1aff671664c6ccb2bd21ed5e32/data). Không phát hiện khác biệt trong mã, tên, loại, cha, mã bưu chính, diện tích, dân số hoặc trích dẫn ở các trường nguồn đã nhập. Ngày dựng: 02/11/2026; mốc bao phủ của nguồn: 20/09/2026. Đây là đối chiếu với nguồn dự án dùng, không phải xác nhận độc lập từng văn bản pháp luật.
- Trước migration, PostgreSQL khớp từng dòng với 10.794 đơn vị v1 và 3.355 đơn vị v2 đang phục vụ, kể cả 34 trích dẫn văn bản khác nhau. Bản xuất v2 cũ khớp với dữ liệu nhập sau quy đổi các kiểu tương ứng.
- Không có dòng trùng, mã trùng trong cùng cấp, mã thiếu/sai độ rộng, cha mồ côi hoặc số xã/phường theo tỉnh v2 bị lệch. V1 có 6 nhóm tên riêng cấp huyện và 18 nhóm tên riêng cấp xã trùng trong cùng cha nhưng khác loại và `full_name`; giữ nguyên, không dùng tên riêng làm khóa.
- Tên tỉnh `79` là `TP. Hồ Chí Minh`, `full_name` là `Thành phố Hồ Chí Minh` trong cả dữ liệu cũ và nguồn v2 đã đối chiếu; giữ nguyên vì quy tắc loại tiền tố mới áp dụng cho wards.

## Chuẩn hóa và định dạng trao đổi JSON

Các đường dẫn `data/` dưới đây là nguồn JSON tại thời điểm kiểm kê. Hiện bộ dữ liệu chuẩn nằm trong `migrations/0015_seed_administrative_catalog_v1.sql` và `migrations/0016_seed_administrative_catalog_v2.sql`; có thể xuất lại cùng định dạng JSON qua `catalog_data export`.

| Tệp | Kết quả |
|---|---|
| `data/v1/provinces.json`, `data/v1/districts.json`, `data/v1/wards.json` | Giữ dữ liệu lịch sử và quan hệ cha; bổ sung `slug`. |
| `data/v2/provinces.json` | 34 dòng; bổ sung `level`, `parent_code`, `slug`. Số đơn vị cấp xã theo nguồn lưu ở `reported_child_count`. |
| `data/v2/wards.json` | 3.321 dòng; bổ sung `level` và `slug`. `full_name` có danh xưng `Phường`, `Xã` hoặc `Đặc khu`; `name` bỏ danh xưng. |
| `data/provinces.json`, `data/wards.json` | Gộp vào nguồn chuẩn dưới `data/v2/`; bỏ bản sao. |
| `data/manifest.json`, `data/v2/manifest.json` | Đã bỏ; thông tin xuất xứ v2 được ghi ở mục trên. |
| `package.json` | Manifest lệnh dự án, không chứa bản ghi địa giới; cập nhật lệnh nạp danh mục. |

Tệp ward v2 giữ `type` và `parent_code` để nhập dữ liệu và thiết lập quan hệ. Bỏ `parent_full_name` vì 3.321/3.321 dòng khớp với tên tỉnh tham chiếu. `area_km2` là số JSON. Nguồn để trống dân số của `20333` (Đặc khu Hoàng Sa); lưu `null`, không gán `0` hay suy đoán. Giữ đủ mã bưu chính, diện tích, dân số nguồn và trích dẫn trong các hồ sơ PostgreSQL, dù không trả `profile` trong API.

Lưu ý cho consumer: `postal_code` không duy nhất toàn quốc (cùng mã có thể xuất hiện ở nhiều tỉnh), không dùng làm khóa. Bảy ward v2 có `name_en` chứa dấu nháy cong U+2019 (`Ea H’Leo`, `Cư M’gar`, `Ea M’Droh`, `M’Drắk`, `Cư M’ta`, `B’Lao`, `D’Ran`); giữ nguyên theo nguồn, `slug` vẫn thuần ASCII.

Ví dụ v2: `00004` → `Ba Đình` / `Phường Ba Đình` / `ba-dinh`; `20333` → `Hoàng Sa` / `Đặc khu Hoàng Sa` / `hoang-sa`.

## Xác nhận sau migration

Đã tạo và phục hồi thử bản sao lưu PostgreSQL trước khi chạy migration `0006` trên database local. Sau migration, xuất và đối chiếu từng trường của cả 14.149 đơn vị với JSON chuẩn: **0 sai lệch**. Còn đủ 34 hồ sơ tỉnh, 3.321 hồ sơ cấp xã và 34 trích dẫn; không có ward mồ côi hoặc thiếu `full_name`. Có 994 mã ward v2 bắt đầu bằng `0`, được giữ nguyên dưới dạng chuỗi. Truy vấn chi tiết ward `00004` dùng chỉ mục duy nhất `(level, code)`.

Bộ acceptance kiểm tra cả DB trống và DB từ migration `0005`, tính nguyên tử khi migration/import lỗi, ràng buộc khóa và dữ liệu, cùng toàn bộ 12 endpoint v1/v2.

## Đối chiếu hành chính hai chiều

Đọc trực tiếp [workbook của Cục Thống kê](https://danhmuchanhchinh.nso.gov.vn/TAPTIN/BangChuyendoi%C4%90VHCmoi_cu_final.xlsx), SHA-256 `213966723785859dedd7c88965d6f12f8c3c508c91796e003804cf60a1054fc2`. Đối chiếu bằng mã chính thức, cấp và quan hệ cha trước/sau. Khác biệt cách viết địa danh không thay mã đã kiểm chứng; tên trả về lấy từ danh mục v1/v2, không lấy từ workbook. Đối chiếu tên và loại hiện hành của v2 vẫn theo các nguồn ở trên.

Seed có **10.632 cặp có căn cứ**: 63 cấp tỉnh theo Nghị quyết `202/2025/QH15`, 10.564 cấp xã và 5 huyện chuyển thành đặc khu. Các dòng workbook 426, 912, 1260, 6211, 8914 và 10030 được điều chỉnh theo văn bản và mã danh mục; seed giữ tham chiếu dòng và văn bản. Dòng 5723 dùng [Nghị định 07/NĐ-CP](https://vanban.chinhphu.vn/default.aspx?docid=83293&pageid=27160) để nối tên Hưng Yên trong v1 với Hưng Yên Nam, rồi dùng Nghị quyết `1678/NQ-UBTVQH15` cho quan hệ sang xã Yên Trung. Không dùng bản dữ liệu tổng hợp của bên thứ ba.

Các trường hợp được đánh dấu `incomplete` thay vì đoán:

- Dòng 4179: workbook ghi Kim Trung nhưng danh mục v1 ghi Kim Chung cho mã `12664`; không gán quan hệ với xã Hưng Hà (`12586`) từ dòng này.
- Dòng 4748: xã Kim Đông (`14698`) nhận khu vực bãi bồi chưa có mã đơn vị hành chính nguồn. Vẫn trả các tiền thân có mã và đã đối chiếu.

Các huyện không có quan hệ kế thừa trực tiếp và không phải năm huyện chuyển thành đặc khu trả `no_mapping`. Xem [hợp đồng API chuyển đổi](api/conversion.md).
