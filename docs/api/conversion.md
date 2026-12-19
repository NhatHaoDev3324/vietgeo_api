# Chuyển đổi địa chỉ hành chính hai chiều

API đối chiếu danh mục [v1](v1.md) trước 01/07/2025 với danh mục [v2](v2.md) hiện đang nạp. Kết quả được giới hạn bởi các quan hệ có căn cứ; không tra theo tên tự do, địa chỉ đường phố hay tọa độ. Không dùng mã trùng, tên gần giống hoặc tỉnh sau sáp nhập để tự chọn xã đích.

API chỉ cung cấp hai endpoint gọn cho API gateway: `200 OK` trả **mảng địa chỉ đích trực tiếp**, không envelope, không địa chỉ nguồn, không metadata quan hệ/căn cứ. Trạng thái nằm ở header `X-Conversion-Status`.

## Gửi yêu cầu

Gửi JSON với `Content-Type: application/json`, không có dấu `/` cuối URL. Mọi mã là **chuỗi ASCII** giữ số `0` đầu.

Các endpoint nhận `local=vn|en` (mặc định `vn`). `local=en` dùng tên, loại và slug tiếng Anh, giống danh mục v1/v2.

| Endpoint | Body | Quy tắc |
|---|---|---|
| `POST /api/cv/old-to-new` | `province_code` (2 chữ số), `district_code` (3, tùy chọn), `ward_code` (5, tùy chọn) | Tra đơn vị sâu nhất được gửi. Có thể gửi mã xã mà không gửi mã huyện. Nếu gửi đủ mã, chúng phải thuộc cùng địa chỉ. Trả mảng địa chỉ đích v2. |
| `POST /api/cv/new-to-old` | `province_code` (2 chữ số), `ward_code` (5 chữ số), đều bắt buộc | Mã xã/phường/đặc khu phải thuộc tỉnh đã gửi. Trả mảng địa chỉ tiền thân v1. |

Ví dụ:

```sh
curl -X POST http://127.0.0.1:3000/api/cv/old-to-new \
  -H 'Content-Type: application/json' \
  -d '{"province_code":"01","ward_code":"00016"}'
```

Phường Ngọc Hà cũ (`00016`) có hai đơn vị liên quan trong v2: phường Ba Đình (`00004`) và phường Ngọc Hà (`00008`); không thể chọn một phường chỉ từ mã xã cũ. Gửi `{"province_code":"01","ward_code":"00004"}` vào `new-to-old` sẽ trả danh sách tiền thân của phường Ba Đình, trong đó có phường Ngọc Hà cũ và các phường được nhập toàn bộ như Trúc Bạch và Quán Thánh.

## Đọc kết quả

Body `200 OK` là mảng địa chỉ đích, được sắp theo mã đơn vị đích, không lặp. Mỗi mục có `province` và có thể có `district`, `ward` tùy cấp; mỗi đơn vị giữ năm trường `code`, `name`, `full_name`, `type`, `slug` theo `local`. Mảng luôn được giữ kể cả khi chỉ có một đích.

- `POST /api/cv/old-to-new` với `{"province_code":"96","ward_code":"32092"}` trả một địa chỉ gồm `province` (Cà Mau) và `ward` (Hồ Thị Kỷ).
- `POST /api/cv/new-to-old?local=en` với `{"province_code":"01","ward_code":"00004"}` trả tất cả địa chỉ tiền thân; một mục gồm `province` (Ha Noi), `district` (Ba Dinh) và `ward` (Truc Bach).

Header `X-Conversion-Status` giữ giá trị `mapped`, `no_mapping` hoặc `incomplete`:

- `mapped`: trả được các quan hệ có căn cứ trong dữ liệu đã đối chiếu.
- `no_mapping`: mã nguồn tồn tại nhưng không có quan hệ trực tiếp; body là `[]`.
- `incomplete`: nguồn ghi nhận phần không có mã, dữ liệu có mâu thuẫn hoặc danh mục đang nạp không khớp hồ sơ đối chiếu. Chỉ trả các mục đã xác minh được, có thể là mảng rỗng hoặc một phần kết quả.

Các phản hồi lỗi vẫn dùng envelope chuẩn.

| HTTP | Ý nghĩa |
|---|---|
| `400 BAD_REQUEST` | Lỗi cú pháp JSON hoặc query lạ/trùng. |
| `404 NOT_FOUND` | Ít nhất một mã hợp lệ về định dạng không tồn tại ở cấp được yêu cầu. |
| `415 UNSUPPORTED_MEDIA_TYPE` | Body không gửi dưới dạng JSON. |
| `422 VALIDATION_ERROR` | Sai `local`, sai cấu trúc, thiếu mã bắt buộc, sai định dạng hoặc sai quan hệ tỉnh/huyện/xã. `errors` chỉ ra trường sai đối với quy tắc query, mã và quan hệ. |
| `503 DATASET_UNAVAILABLE` | Chưa nạp đủ hai danh mục. Các lỗi DB và vận hành theo [quy ước chung](v1.md#lỗi-và-vận-hành-v1-và-v2). |

## Nguồn và phạm vi

- **Cấp tỉnh:** [Nghị quyết 202/2025/QH15](https://vanban.chinhphu.vn/?classid=1&docid=213930&orggroupid=1&pageid=27160), Điều 1, khoản 1–24. 63 mã v1 có căn cứ đối chiếu sang 34 mã v2. Không suy ra quan hệ tỉnh bằng cách gộp dữ liệu cấp xã.
- **Cấp xã và huyện chuyển thành đặc khu:** [bảng chuyển đổi ĐVHC mới-cũ của Cục Thống kê](https://danhmuchanhchinh.nso.gov.vn/Doi_Chieu_Moi.aspx), sheet `Tổng hợp_không merge` (tên sheet trong tệp có dấu cách cuối); đối chiếu mã và cấp cha với hai bộ JSON của dự án. Giữ riêng mỗi dòng chuyển giao diện tích/dân số. Các mã hoặc cấp cha sai đã có căn cứ sửa được ghi rõ theo số dòng và nghị quyết trong công cụ dựng dữ liệu. Không dùng dữ liệu suy đoán từ tên.
- **Cấp huyện:** chỉ có quan hệ trực tiếp được ghi nhận cho Bạch Long Vĩ, Cồn Cỏ, Hoàng Sa, Lý Sơn và Côn Đảo khi chuyển thành đặc khu. Huyện khác không có đơn vị kế thừa trực tiếp ở cấp huyện; gửi mã xã để tra chi tiết. Không coi tập hợp các xã đích suy ra từ một huyện là đơn vị kế thừa của huyện đó.
- **Giới hạn:** vùng bãi bồi ven biển do huyện Kim Sơn quản lý được ghi vào xã Kim Đông (`14698`), nhưng vùng này không có mã đơn vị nguồn. Xem [báo cáo kiểm kê](../data-audit.md) về các mâu thuẫn còn lại và mốc bao phủ danh mục. Kết quả không định vị thôn/tổ dân phố, điểm trên bản đồ hoặc phần cụ thể của một xã bị chia. Không áp dụng các đợt điều chỉnh chưa có trong hồ sơ đối chiếu.
- **Quan hệ và căn cứ trong dữ liệu:** quan hệ (ví dụ `merged`, `split`, `partial`) và văn bản căn cứ vẫn được lưu trong các bảng đối chiếu để kiểm toán dữ liệu, nhưng không còn xuất ra API gateway.

Migration `0013` tạo ba bảng độc lập `administrative_conversion_units`, `administrative_conversion_edges`, `administrative_conversion_sources`; `0014` nạp dữ liệu đối chiếu đã kiểm tra. Chạy migrations trước khi khởi động binary mới; không cần import lại v1/v2 nếu hai danh mục đã có. Hai bảng đơn vị gốc và định dạng import/export không đổi. Khi cần kiểm toán seed, dùng tệp nguồn ở trên cùng bộ JSON xuất của hai danh mục tương ứng với migration `0014`, không dùng bộ đã nhập hoặc cập nhật sau đó. Chạy `python scripts/build-conversion-migration.py <workbook.xlsx> <catalog-export-dir> <output.sql>` trên đúng phiên bản repo và chọn tệp SQL đầu ra riêng. Script kiểm tra SHA-256 và không cần thư viện ngoài. Không chạy lại hoặc chỉnh sửa migration đã áp dụng.
