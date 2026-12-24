# Hướng dẫn phát hành VietGeo (Developer Ecosystem)

Tài liệu này mô tả quy trình phát hành và publish package cho hệ sinh thái VietGeo:
- Backend Rust (image Docker, không publish crate)
- JavaScript/TypeScript SDK (`vietgeo` trên npm)
- Rust SDK (`vietgeo` trên crates.io)
- Public OpenAPI (`openapi/vietgeo.openapi.yaml`)

**Quy tắc vàng:** Không tự động publish package hoặc tạo release chính thức khi chưa có sự cho phép của chủ dự án. Không commit token, API key, hoặc secrets vào repository.

---

## 1. Versioning

Hệ sinh thái tuân thủ [Semantic Versioning](https://semver.org/spec/v2.0.0.html):

| Mức | Ý nghĩa | Kích hoạt bởi |
|-----|---------|---------------|
| MAJOR | Thay đổi không tương thích (breaking change) | Commit có `BREAKING CHANGE:` hoặc `feat!:`/`fix!:` |
| MINOR | Thêm tính năng tương thích ngược | Commit có prefix `feat:` |
| PATCH | Sửa lỗi tương thích ngược | Commit có prefix `fix:` hoặc `perf:` |

Version phần mềm backend (`0.4.0` trong `Cargo.toml`) quản lý bởi **release-plz**, không tự sửa trực tiếp.

Version hai SDK (`sdk/js/package.json`, `sdk/rust/Cargo.toml`) quản lý thủ công theo semver, bắt đầu từ `0.1.0`. Khi backend ra `1.0.0`, cân nhắc đưa các SDK lên `1.0.0` nếu contract ổn định.

---

## 2. Chuẩn bị trước khi publish

### 2.1 Backend (không publish crate)

Backend `publish = false` trong `Cargo.toml`. Không publish lên crates.io. Chỉ build image Docker và deploy qua GitHub Actions.

### 2.2 JavaScript/TypeScript SDK (`sdk/js/`)

Trước khi publish lên npm:

1. Đảm bảo `sdk/js/package.json` có:
   - `name: "vietgeo"`
   - `version` (tuân thủ semver)
   - `license: "MIT"`
   - `repository.url` trỏ tới `https://github.com/NhatHaoDev3324/vietgeo_api`, `directory: "sdk/js"`
   - `files: ["dist"]`
   - `exports` với `types` và `import`
   - `engines.node` và `engines.bun`

2. Chạy toàn bộ kiểm tra:
   ```sh
   cd sdk/js
   npm ci
   npx tsc --noEmit
   npx prettier --check src tests
   npx vitest run
   npm run build
   ```

3. Kiểm tra package exports:
   ```sh
   cd sdk/js
   npm pack --dry-run
   ```

4. Đảm bảo không có secret, token, API key trong package.

### 2.3 Rust SDK (`sdk/rust/`)

Trước khi publish lên crates.io:

1. Đảm bảo `sdk/rust/Cargo.toml` có:
   - `name = "vietgeo"`
   - `version` (tuân thủ semver)
   - `license = "MIT"`
   - `repository` và `documentation`
   - `readme = "README.md"`
   - Tất cả public API có documentation comment (`///`)

2. Chạy toàn bộ kiểm tra:
   ```sh
   cd sdk/rust
   cargo fmt --all -- --check
   cargo clippy --locked --all-targets --all-features -- -D warnings
   cargo test --locked --all-features
   cargo doc --locked --no-deps
   cargo build --locked --release
   ```

3. Kiểm tra metadata publish:
   ```sh
   cd sdk/rust
   cargo publish --dry-run
   ```

---

## 3. Publish lên npm (JavaScript/TypeScript SDK)

### 3.1 Chuẩn bị xác thực (không commit token)

Sử dụng [npm Trusted Publishing](https://docs.npmjs.com/managing-package-access/trusted-publishing) nếu có thể:

1. Trong GitHub **Settings → Secrets and variables → Actions**, thêm:
   - Không cần secret nếu dùng Trusted Publishing (kết nối npm org với GitHub repo).
2. Hoặc thêm secret `NPM_TOKEN` nếu publish thủ qua GitHub Actions.

### 3.2 Publish thủ công (không tự động)

```sh
cd sdk/js
npm publish --access public
```

Chỉ publish khi đã có sự cho phép của chủ dự án.

### 3.3 Cài đặt bởi người dùng

```sh
npm install vietgeo
yarn add vietgeo
pnpm add vietgeo
bun add vietgeo
```

---

## 4. Publish lên crates.io (Rust SDK)

### 4.1 Chuẩn bị xác thực

1. Đăng nhập crates.io: `cargo login` (token lưu ở `~/.cargo/credentials`, **không commit**)
2. Trong GitHub Actions, sử dụng secret `CARGO_REGISTRY_TOKEN` nếu publish tự động.

### 4.2 Publish thủ công

```sh
cd sdk/rust
cargo publish --dry-run   # kiểm tra trước khi publish thật
cargo publish             # chỉ khi đã có sự cho phép
```

---

## 5. GitHub Actions workflows

Các workflow đã thiết lập:

| File | Mục đích | Kích hoạt |
|------|----------|-----------|
| `.github/workflows/ci.yml` | CI backend (fmt, clippy, test, build, acceptance) | PR vào `main`, push `main` |
| `.github/workflows/deploy.yml` | Build và deploy image Docker | Sau CI thành công |
| `.github/workflows/release-plz.yml` | Version, changelog, tag, GitHub Release (backend) | Push `main` |
| `.github/workflows/sdk-js.yml` | CI JS/TS SDK (typecheck, prettier, vitest, build) | PR/push ảnh hưởng `sdk/js/` |
| `.github/workflows/sdk-rust.yml` | CI Rust SDK (fmt, clippy, test, doc, build) | PR/push ảnh hưởng `sdk/rust/` |

**Workflow publish (npm/crates.io) chưa được bật tự động.** Chỉ thêm khi chủ dự án cho phép và đã cấu hình secret/Trusted Publishing.

---

## 6. Changelog

- Backend: `CHANGELOG.md` được release-plz quản lý, không sửa tay.
- JS/TS SDK: Tạo `sdk/js/CHANGELOG.md` nếu cần, tuân thủ [Keep a Changelog](https://keepachangelog.com/).
- Rust SDK: Tạo `sdk/rust/CHANGELOG.md` nếu cần.

Mỗi release phải có release notes mô tả:
- Những thay đổi trong API (nếu có)
- Những method mới trong SDK
- Cách nâng cấp từ version trước

---

## 7. Checklist trước khi release chính thức

- [ ] Backend: `cargo fmt --all -- --check` pass
- [ ] Backend: `cargo clippy --locked --all-targets --all-features -- -D warnings` pass
- [ ] Backend: `cargo test --locked --all-features` pass
- [ ] Backend: `cargo build --locked --release` pass
- [ ] JS/TS SDK: `npx tsc --noEmit` pass
- [ ] JS/TS SDK: `npx vitest run` pass (12/12 tests)
- [ ] JS/TS SDK: `npm run build` pass
- [ ] Rust SDK: `cargo fmt --all -- --check` pass
- [ ] Rust SDK: `cargo clippy ... -- -D warnings` pass
- [ ] Rust SDK: `cargo test ...` pass (4 unit + 1 doc)
- [ ] Rust SDK: `cargo build --release` pass
- [ ] OpenAPI: `openapi/vietgeo.openapi.yaml` khớp với backend (không có endpoint mới không có trong backend)
- [ ] Không có secret/token/API key trong commit
- [ ] Có sự cho phép của chủ dự án

---

## 8. Các bước để chính thức publish

1. Chủ dự án xem xét và duyệt Pull Request chứa SDK + OpenAPI.
2. Merge PR vào `main`.
3. Chạy CI/CD, đảm bảo tất cả test pass.
4. (Khi được cho phép) Publish JS/TS SDK: `cd sdk/js && npm publish --access public`
5. (Khi được cho phép) Publish Rust SDK: `cd sdk/rust && cargo publish`
6. Tạo Git tag và GitHub Release qua release-plz (backend) hoặc thủ công (SDK).
7. Cập nhật `docs/ROADMAP.md` nếu cần.

---

## 9. Liên hệ

- Repository: https://github.com/NhatHaoDev3324/vietgeo_api
- OpenAPI: `openapi/vietgeo.openapi.yaml`
- JS/TS SDK: `sdk/js/`
- Rust SDK: `sdk/rust/`
