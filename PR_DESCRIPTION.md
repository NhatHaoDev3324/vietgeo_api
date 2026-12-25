## PR Title

**feat(sdk): redesign VietGeo client with ProvinceTree and children**

---

# Pull Request: Redesign VietGeo SDK

**Base:** `main` ← **Compare:** `dev`

---

## 📋 Mô tả tổng quan

PR này thiết kế lại SDK VietGeo (JavaScript/TypeScript và Rust) thành một class duy nhất `VietGeo`, thay thế cho ba class cũ `VietGeoV1`, `VietGeoV2`, `VietGeoClient`. Mục tiêu là đơn giản hóa API, giảm method trùng lặp, cải thiện type safety và thêm cache in-memory.

---

## 🔴 Breaking Changes (quan trọng)

| Thành phần cũ | Thành phần mới | Lưu ý |
|---|---|---|
| `new VietGeoV1()` | `new VietGeo("v1")` | Cần `mut` ở Rust |
| `new VietGeoV2()` | `new VietGeo("v2")` | Cần `mut` ở Rust |
| `new VietGeoClient()` | Xóa (không còn tồn tại) | Dùng `VietGeo` trực tiếp |
| `v1.children(code)` | `geo.children(code)` | Tên method mới, dùng chung V1/V2 |
| `v2.children(code)` | `geo.children(code)` | Trả về `ChildrenResult` enum |
| `v1.districts(code)` | `geo.children(code)` (V1) | Gộp vào `children()` |
| `v2.wards(code)` | `geo.children(code)` (V2) | Gộp vào `children()` |
| `v1.getDistrict()` | Xóa | Dùng `children()` thay thế |
| `v2.getWard()` | `geo.children(code)` (V2) | Gộp vào `children()` |
| `v1.districtPath()` | `geo.districtPath(code)` (V1) | Giữ lại, chỉ V1 |
| `v1.wardPath()` | `geo.path(code)` | Đổi tên thành `path()` |
| `v2.wardPath()` | `geo.path(code)` | Đổi tên thành `path()` |
| `client.convertOldToNew()` | `geo.convert(body, {from:'v1',to:'v2'})` | Gộp thành 1 method |
| `client.convertNewToOld()` | `geo.convert(body, {from:'v2',to:'v1'})` | Gộp thành 1 method |
| `client.home()`, `.health()`, `.ready()` | Xóa | Endpoint chung không còn expose qua SDK |

**Lưu ý:** `"auto"` version không được hỗ trợ. Mã V1 và V2 có thể trùng (ví dụ `"01"`), SDK sẽ không đoán được phiên bản đúng → người dùng phải chọn rõ `"v1"` hoặc `"v2"`.

---

## 🆕 Các tính năng mới

### JS SDK (`sdk/js/`)

**Constructor mới:**
```typescript
const geo = new VietGeo("v1");  // hoặc "v2"
// hoặc cấu hình chi tiết
const geo = new VietGeo({ version: "v2", local: "vn", cache: true });
```

**Method chính:**
- `provinces(local?)` → trả về `ProvinceTree` enum (`{ version: 'v1', data: [...] }` hoặc `{ version: 'v2', data: [...] }`)
- `children(code, local?)` → trả về `ChildrenResult` enum (huyện V1 hoặc xã V2)
- `path(code, local?)` → đường dẫn tổ tiên cấp xã/phường
- `districtPath(code, local?)` → đường dẫn cấp huyện, chỉ V1
- `search(keyword, local?)` → tìm kiếm phía client (mã/tên/slug)
- `getUnit(code, local?)` → lấy đơn vị theo mã
- `convert(body, {from, to}, local?)` → chuyển đổi V1↔V2

**Cache:** Tự động bật, TTL có thể cấu hình. Dữ liệu đã fetch sẽ không gọi lại HTTP.

**Lỗi:** `VietGeoError`, `VietGeoValidationError`, `VietGeoNotFoundError`, `VietGeoNotSupportedError`, `VietGeoNetworkError`.

### Rust SDK (`sdk/rust/`)

**Constructor mới:**
```rust
let mut geo = VietGeo::new("v1")?;  // Cần `mut` vì cache mutable
// hoặc
let mut geo = VietGeo::with_config(VietGeoConfig { ... })?;
```

**Method chính (tương đương JS):**
- `provinces(&mut self, local?)` → `ProvinceTree::V1(Vec<ProvinceBranchV1>)` hoặc `ProvinceTree::V2(Vec<ProvinceBranchV2>)`
- `children(&mut self, code, local?)` → `ChildrenResult::V1(Vec<DistrictBranchV1>)` hoặc `ChildrenResult::V2(Vec<WardUnit>)`
- `path(&mut self, code, local?)` → `Vec<AddressPathV1>`
- `district_path(&mut self, code, local?)` → `Vec<DistrictPathV1>`, chỉ V1
- `search(&mut self, keyword, local?)` → `Vec<UnitMatch>`
- `get_unit(&mut self, code, local?)` → `Option<UnitMatch>`
- `convert(&mut self, body, from, to, local?)` → `Vec<ConversionAddress>`

**Class cũ (`VietGeoV1`, `VietGeoV2`, `VietGeoClient`):** Vẫn tồn tại trong module `client.rs` nhưng đánh dấu `#[allow(dead_code)]` và **không re-export** ở cấp độ crate. Chỉ `VietGeo` là entry point chính.

---

## 📊 So sánh method trước và sau

| Method cũ | Method mới | Ghi chú |
|---|---|---|
| `VietGeoV1.tree()` | `geo.provinces()` | Trả về `ProvinceTree` |
| `VietGeoV2.tree()` | `geo.provinces()` | Trả về `ProvinceTree` |
| `VietGeoV1.children()` | `geo.children()` | V1: trả về `ChildrenResult.V1(DistrictBranchV1[])` |
| `VietGeoV2.children()` | `geo.children()` | V2: trả về `ChildrenResult.V2(WardUnit[])` |
| `VietGeoV1.districtPath()` | `geo.districtPath()` | Chỉ V1 |
| `VietGeoV1.wardPath()` | `geo.path()` | Cả hai phiên bản |
| `VietGeoV2.wardPath()` | `geo.path()` | Cả hai phiên bản |
| `client.convertOldToNew()` | `geo.convert(body, {from:'v1',to:'v2'})` | Gộp |
| `client.convertNewToOld()` | `geo.convert(body, {from:'v2',to:'v1'})` | Gộp |

---

## ✅ Kiểm tra đã chạy (Verify)

### JS SDK (`sdk/js/`)
- `tsc --noEmit` → exit 0 ✅
- `prettier --check src tests` → pass ✅
- `vitest run` → 46/46 tests pass ✅

### Rust SDK (`sdk/rust/`)
- `cargo clippy --locked --all-targets --all-features -- -D warnings` → pass ✅
- `cargo fmt --check` → pass ✅
- `cargo test --locked --all-features` → 19 unit tests + 5 doctests pass ✅

---

## 🚨 Rủi ro cần biết

1. **Breaking change:** Code cũ sử dụng `VietGeoV1`, `VietGeoV2`, `VietGeoClient` sẽ không biên dịch/run được. Cần migrate theo bảng trên.
2. **Rust `&mut self`:** Tất cả method của `VietGeo` cần `mut` binding (`let mut geo = ...`).
3. **Không có `"auto"`:** Nếu mã địa giới trùng giữa V1 và V2, SDK không đoán được phiên bản. Phải chọn rõ `"v1"` hoặc `"v2"`.
4. **`districts()`/`wards()` đã bị xóa:** Dùng `children()` thay thế.

---

## 📝 Checklist trước khi merge

- [ ] JS `tsc --noEmit` pass
- [ ] JS `vitest` 46/46 pass
- [ ] JS `prettier` pass
- [ ] Rust `cargo clippy -- -D warnings` pass
- [ ] Rust `cargo fmt` pass
- [ ] Rust `cargo test` pass
- [ ] Cập nhật `README.md` với ví dụ mới (nếu cần)
- [ ] Cập nhật `openapi/vietgeo.openapi.yaml` (nếu endpoint thay đổi)
- [ ] Cập nhật docs SDK (JS/TS và Rust)

---

## 🔗 Liên kết liên quan

- [AGENTS.md](/AGENTS.md) — quy tắc vận hành repo
- [SDK JS](/sdk/js/) — source JavaScript/TypeScript
- [SDK Rust](/sdk/rust/) — source Rust
- [Hướng dẫn sử dụng](/docs/api/) — tài liệu API

---

**Commit chi tiết:**
- `dd740cf` feat(sdk): redesign VietGeo client with ProvinceTree and children
- `13f1dd0` feat(sdk): commit remaining VietGo redesign files

**Files thay đổi:** 28 files

---

Bạn có thể copy toàn bộ nội dung trên vào form tạo PR trên GitHub. Nếu cần điều chỉnh gì (title, mô tả, checklist...), hãy cho tôi biết.