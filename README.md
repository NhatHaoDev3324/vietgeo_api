# VietGeo API

REST API chỉ đọc danh mục đơn vị hành chính Việt Nam: **v1** cho mô hình tỉnh → huyện → xã trước 01/07/2025; **v2** cho mô hình tỉnh → xã từ 01/07/2025. Stack: Rust, Tokio, Axum, SQLx, PostgreSQL và `tracing`. Nguồn và điều khoản: [Giấy phép dữ liệu](#giấy-phép-dữ-liệu).

## Chạy trên máy phát triển

1. Cài Rust stable (edition 2024; dự án kiểm tra trên Rust 1.100) và PostgreSQL 16+. Windows dùng Rust MSVC với Visual Studio Build Tools. `cargo fetch --locked` tải dependency đã khóa. Bun là tùy chọn để chạy các lệnh tắt.
2. Chạy PostgreSQL, tạo database `vietgeo` và role truy cập. Local mới có thể dùng các lệnh `psql` sau với tài khoản quản trị:
   ```sql
   CREATE ROLE vietgeo LOGIN;
   \password vietgeo
   CREATE DATABASE vietgeo OWNER vietgeo;
   ```
   Không chạy lại câu tạo role/database nếu đã có. Production tách role sở hữu schema, importer có quyền ghi và API chỉ đọc. Dùng kết nối riêng, TLS `sslmode=verify-full` theo CA của DB.
3. Sao chép [`.env.example`](.env.example) sang `.env` nếu cần và điền `DATABASE_URL` với URL-encoding cho các ký tự đặc biệt trong mật khẩu. API chỉ đọc `.env` ở thư mục chạy hiện tại. Biến tiến trình ghi đè `.env`; production có thể cấp biến qua môi trường mà không cần file. Không lưu secret trong Git.
4. Chạy migrations với kết nối PostgreSQL trực tiếp, không qua transaction pooling. Lệnh tự nạp v1 và v2 nếu các danh mục còn trống. Nếu nâng cấp production, xem [quy trình nâng cấp PostgreSQL](#nâng-cấp-postgresql) trước khi chạy.
   ```sh
   cargo run --locked --bin migrate_database -- migrations
   ```
5. Chạy API:
   ```sh
   cargo run --locked --bin vietgeo_api
   ```
   Mặc định API nghe tại `http://127.0.0.1:3000` (đổi cổng bằng `APP_PORT` trong `.env`): [Swagger UI](http://127.0.0.1:3000/docs), [liveness](http://127.0.0.1:3000/health), [readiness](http://127.0.0.1:3000/ready). Windows nếu linker không ghi được vào `target`, trong PowerShell đặt `$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'VietGeo\cargo-target'` trước lệnh Cargo.

## Chạy bằng Docker Compose

Cần Docker Engine/Docker Desktop đang chạy, Compose v2 có `--wait` và BuildKit. Image build Rust release multi-stage; runtime Debian chạy UID/GID `10001`, không phải root. Compose chỉ publish API tại `127.0.0.1:3000`; PostgreSQL không publish port. Không mở trực tiếp API HTTP ra Internet.

### Chuẩn bị cấu hình và secrets

Copy `.env.docker.example` thành `.env.docker`. Luôn truyền `--env-file .env.docker` để Compose không tự đọc `.env` dùng cho chạy native. File này chỉ chứa cấu hình/path, không cần `DATABASE_URL` hay mật khẩu. Hai mật khẩu được đọc từ Docker secrets dạng file; đây là file plaintext trên host, không phải secret store mã hóa.

Linux/macOS, tạo mật khẩu ngẫu nhiên mới cho **DB mới**:

```sh
cp .env.docker.example .env.docker
umask 077
mkdir -p secrets
openssl rand -hex 32 > secrets/postgres_password
openssl rand -hex 32 > secrets/api_password
```

Trên Docker Engine Linux rootful, file-based Compose secrets giữ quyền của file host: bảo đảm UID `10001` đọc được hai file, chẳng hạn `sudo chown 10001:10001 secrets/postgres_password secrets/api_password` và `sudo chmod 0400 secrets/postgres_password secrets/api_password`. Không làm file world-readable. Docker rootless/user-namespace cần ánh xạ UID tương ứng, không áp mù UID của host.

Windows PowerShell, không in mật khẩu ra terminal:

```powershell
Copy-Item .env.docker.example .env.docker
New-Item -ItemType Directory -Force secrets | Out-Null
$rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
foreach ($name in @("postgres_password", "api_password")) {
    $bytes = New-Object byte[] 32
    $rng.GetBytes($bytes)
    $password = [BitConverter]::ToString($bytes).Replace("-", "")
    [IO.File]::WriteAllText((Join-Path (Get-Location) "secrets/$name"), $password, [Text.Encoding]::ASCII)
}
$rng.Dispose()
Remove-Variable password, bytes
```

Hạn chế ACL của thư mục `secrets` cho tài khoản vận hành trên Windows. Không chạy lại đoạn tạo mật khẩu trên DB đang dùng. Init script chỉ chạy khi volume PostgreSQL trống; đổi file không tự đổi mật khẩu role trong DB. Entrypoint URL-encode credentials khi tạo kết nối; không bake secret vào image hoặc truyền mật khẩu bằng build arg.

### Khởi tạo và chạy

Các lệnh dưới đây dành cho **database Compose mới**, không phải lệnh nâng cấp production:

```sh
docker compose --env-file .env.docker config --quiet
docker compose --env-file .env.docker build
docker compose --env-file .env.docker up -d --wait db
docker compose --env-file .env.docker run --rm migrate
docker compose --env-file .env.docker up -d --wait api
```

`migrate` và `catalog` là service one-shot trong profile `tools`; `run` service tường minh không cần bật profile. API không tự migration/import khi restart. Init PostgreSQL tạo role `vietgeo_api` chỉ có quyền đọc, kể cả bảng được owner tạo qua các migration sau. CLI dùng credential owner riêng.

Image có healthcheck `/ready`; chưa migration/nạp đủ hai danh mục thì API không healthy. Khi đã khởi tạo, dùng `docker compose --env-file .env.docker up -d --wait` để chạy lại mà không nạp lại dữ liệu.

Compose tạo mạng bridge `vietgeo_network` cho toàn bộ stack; API, migration và importer tiếp tục kết nối PostgreSQL qua `db:5432`. Nếu chạy thêm một stack riêng trên cùng host, đặt `VIETGEO_NETWORK` thành tên khác để tránh trùng mạng.

### Log, cache và xuất dữ liệu trong container

```sh
docker compose --env-file .env.docker ps
docker compose --env-file .env.docker logs --tail 100 api
docker compose --env-file .env.docker exec api cat /app/logs/vietgeo-log-health.json
```

Các named volume giữ PostgreSQL, log/thống kê và bộ export. Cache vẫn ở RAM, reset khi restart; counter hit/miss có trong mục `cache` của file monitor. `docker compose down` giữ các volume; **không dùng `down -v` trên DB cần giữ**.

Xuất vào đường dẫn mới trong volume, rồi copy ra host:

```sh
docker compose --env-file .env.docker run --name vietgeo-export catalog export /exports/catalog-001
docker cp vietgeo-export:/exports/catalog-001 ./exported-catalogs
docker rm vietgeo-export
```

Chọn tên container/đích mới cho lần xuất tiếp theo; không ghi đè JSON nguồn. Trước nâng cấp DB đang dùng, thực hiện [backup/restore và cửa sổ bảo trì](#nâng-cấp-postgresql), không sửa migration cũ. Khi phát hành image, dùng tag riêng và lưu image digest đã kiểm chứng; base tag nhận patch nên build lại có thể lấy bản vá mới.

Nếu dùng reverse proxy riêng tại host, peer API thấy có thể là gateway Docker chứ không phải `127.0.0.1`. Chỉ đặt `TRUSTED_PROXY_CIDRS` theo địa chỉ proxy thực tế đã xác minh, không tin toàn bộ mạng. `HTTP_PORT` chỉ đổi cổng host; bên trong container vẫn là `3000`. Compose này dành cho một instance API.

## Phát hành phiên bản phần mềm

Chỉ `main` là nhánh phát hành. Tạo nhánh tính năng hoặc sửa lỗi, commit theo [Conventional Commits](https://www.conventionalcommits.org/), rồi mở PR vào `main`. Không dùng nhánh `patch`, `minor` hoặc `major` để chọn version, không tự sửa version trong `Cargo.toml`.

| Prefix | Mức tăng version |
|---|---|
| `feat:` | MINOR, kể cả ở `0.x` |
| `fix:`, `perf:` | PATCH |
| `docs:`, `refactor:`, `test:`, `chore:`, `ci:`, `build:`, `style:`, `revert:` | Không tự kích hoạt bản phát hành |
| `feat!:`, `fix!:` hoặc footer `BREAKING CHANGE:` | MAJOR theo quy ước của dự án; lưu ý ngoại lệ `0.x` bên dưới |

Có thể thêm phạm vi, ví dụ `fix(catalog): handle missing parent codes`. CI kiểm tra tiêu đề PR. Nếu squash PR thông thường, giữ đúng prefix trong tiêu đề commit cuối và giữ footer nếu có. Thay đổi hợp đồng API không tương thích phải có footer `BREAKING CHANGE:`, nêu rõ ảnh hưởng và cách chuyển đổi.

1. Merge PR sau khi check `verify` đạt. Trên `main`, [release-plz](.github/workflows/release-plz.yml) chuẩn bị hoặc cập nhật Release PR có nhãn `release`, với `Cargo.toml`, `Cargo.lock` và `CHANGELOG.md` khi cần. Bot nhóm nhánh nguồn theo phiên bản, ví dụ `origin/release/v0.4.0/release-plz-2026-12-19T02-57-45Z`. Không dùng mẫu này cho nhánh tạo thủ công. Nếu phiên bản dự kiến đổi, bot tạo Release PR thay thế trong nhóm mới rồi đóng PR cũ.
2. Duyệt version và changelog. Nếu GitHub hiển thị **Approve workflows to run** trên PR do bot tạo, bấm phê duyệt để chạy CI; không bỏ qua check `verify`. Sau khi CI đạt, dùng **Create a merge commit** cho Release PR.
3. Chỉ merge Release PR khi sẵn sàng phát hành. release-plz tạo tag `vX.Y.Z` và GitHub Release từ commit tương ứng, không publish lên crates.io.

release-plz 0.5.0 áp dụng quy tắc Cargo cho breaking change ở `0.x`, nên không tự nâng `0.x` lên `1.0.0`. Khi có breaking change đầu tiên, **không merge Release PR nếu version vẫn là `0.x`**. Dùng `release-plz set-version 1.0.0` trên nhánh riêng và đưa phần thay đổi `Cargo.toml` cùng `Cargo.lock` vào PR được duyệt vào `main`; giữ nguyên `CHANGELOG.md` để bot cập nhật trong Release PR `v1.0.0`. Không đổi version trực tiếp trên nhánh Release PR. Từ `1.0.0`, breaking change được tính MAJOR tự động. Đây là version của phần mềm; tăng version không đổi `/api/v1/` hay `/api/v2/`. Chỉ đổi phiên bản endpoint khi có quyết định thay đổi hợp đồng API.

**Thiết lập trên GitHub:** Trong **Settings → Actions → General → Workflow permissions**, bật **Allow GitHub Actions to create and approve pull requests**. Mặc định **Read repository contents and packages permissions** vẫn đủ: workflow cấp quyền ghi riêng cho hai job release. Tạo nhãn `release` nếu chưa có. Trong **Settings → Branches** hoặc **Rulesets**, bảo vệ `main`: yêu cầu PR và check `verify` của GitHub Actions thành công, yêu cầu nhánh cập nhật trước khi merge và không bypass bằng push trực tiếp. Giữ phương thức **Allow merge commits** để merge Release PR.

Local có thể dùng `cargo install --locked --version 0.5.0 release-plz` và `release-plz --version`. Để xem trước mà không tạo PR, tag hay release, chạy `release-plz update` trong **clone tạm có đủ lịch sử và tag**: lệnh sửa file trong clone, không push.

## Deploy qua GitHub Actions và Docker Hub

Workflow [CI](.github/workflows/ci.yml) kiểm tra format, Clippy, test và build release trên PR vào `main` và push lên `main`. Acceptance test chạy với PostgreSQL riêng; không cần Redis. Workflow [Deploy VietGeo](.github/workflows/deploy.yml) chỉ chạy sau CI thành công của push lên `main`, hoặc chạy thủ công trên `main` và kiểm tra lại CI trước khi deploy. Workflow push image `sha-<commit>` cho `linux/amd64` lên Docker Hub, rồi deploy bằng digest qua SSH dưới user `nhathao` vào `~/nhathaodev/vietgeo`. Kiểm tra `uname -m` trên VPS: cấu hình này dành cho `x86_64`. Không cài hoặc cấu hình Nginx.

### Thiết lập GitHub và SSH

1. Tạo repository trên Docker Hub. Trong GitHub **Settings → Secrets and variables → Actions**, thêm variable `DOCKERHUB_REPOSITORY=<namespace>/<repository>` và hai secrets `DOCKERHUB_USERNAME`, `DOCKERHUB_TOKEN`; token có quyền push repository này.
2. Tạo GitHub environment **`production`**. Thêm variables `DEPLOY_HOST` (IP/DNS runner kết nối được), `DEPLOY_PORT` (mặc định `22`), và secrets `DEPLOY_SSH_KEY` (private key deploy riêng), `DEPLOY_KNOWN_HOSTS` (dòng host key SSH đã xác minh với máy chủ; dùng `[host]:port` nếu port không phải 22). Có thể yêu cầu duyệt deployment trong environment. Workflow không tự tin host key chưa xác minh.
3. Thêm public key deploy vào `~/.ssh/authorized_keys` của `nhathao`. Tài khoản này phải chạy được `docker compose version` và Docker không cần `sudo` tương tác; quyền điều khiển Docker tương đương quyền quản trị máy, nên bảo vệ key. Với Docker Hub private, `docker login` trên server dưới đúng user deploy bằng token **chỉ đọc**. Nếu `vix-nuc` chỉ truy cập được từ LAN, cần GitHub runner có đường mạng đến đó; không mở SSH công khai chỉ để workflow chạy.

### Chuẩn bị hai file trên VPS

Trong `~/nhathaodev/vietgeo`, **giữ `docker-compose.yml` và `.env` hiện có**. Dùng [mẫu Compose deploy](deploy/docker-compose.yml) để bổ sung hai service `api` và `migrate` cùng tham chiếu `${VIETGEO_IMAGE}`; không thay nguyên file nếu đang có service PostgreSQL hoặc cấu hình cần giữ. Mẫu không tạo DB mới. PostgreSQL phải chạy và truy cập được từ hai container; nếu DB cùng Compose, URL dùng hostname service (ví dụ `db`), không dùng `localhost`. Khởi động DB trước khi chạy pipeline: script deploy không khởi động hoặc recreate DB.

Đối chiếu [mẫu env VPS](deploy/.env.example) với `.env` trong `~/nhathaodev/vietgeo` và chỉ thêm các biến còn thiếu; **không ghi đè `.env` hiện có**. Nếu thiết lập thư mục mới chưa có `.env`, sao chép mẫu thành `.env`, điền giá trị thật và giới hạn quyền đọc (`chmod 600 .env`). Không đưa `.env` lên Git. Mẫu này dùng cho VPS, không thay `.env.docker.example` của Compose local.

Compose VPS cũng mặc định dùng `vietgeo_network`. Nếu đổi tên mạng trên một stack đang chạy, tạo lại các container bằng cấu hình mới, giữ nguyên volume PostgreSQL. Chỉ xóa mạng cũ sau khi API healthy và không còn container kết nối.

| Biến | Dùng cho |
|---|---|
| `VIETGEO_IMAGE` | Image có tag `sha-<commit>` hoặc digest khi chạy Compose thủ công; CI tạm ghi đè bằng digest vừa build, không sửa `.env`. Cập nhật giá trị này nếu muốn lần chạy thủ công dùng cùng bản đã deploy. |
| `DATABASE_URL` | Role API có quyền đọc danh mục. |
| `MIGRATION_DATABASE_URL` | Kết nối trực tiếp cùng database, bằng role có quyền chạy migration. Nếu cần import lần đầu, role này cũng cần quyền ghi. |
| `HTTP_BIND`, `HTTP_PORT` | Mặc định `127.0.0.1:3000`. Nếu truy cập từ máy khác mà không có proxy, dùng IP LAN và giới hạn firewall; HTTP trực tiếp không mã hóa. |

Hai mẫu Compose truyền cấu hình pool PostgreSQL, cache RAM, log, rate limit, HTTP, CORS và trusted proxy từ file env vào service `api`. Riêng `APP_HOST=0.0.0.0`, `APP_PORT=3000` và `LOG_DIRECTORY=/app/logs` được cố định trong container để khớp mạng Docker, healthcheck và volume log; dùng `HTTP_PORT` để đổi cổng host. Mẫu có DB riêng dùng file mật khẩu thay cho hai URL. Không sao chép `REDIS_*` hay `ACTIVE_SNAPSHOT_TTL_MS` từ cấu hình cũ: phiên bản hiện tại không đọc chúng; dùng `CATALOG_CACHE_TTL_SECONDS` cho cache RAM.

### Thứ tự khởi động

- **CI/CD:** [release.sh](deploy/release.sh) pull đúng image cho `migrate` và `api`, chạy `migrate_database migrations` tới khi thành công, rồi mới cập nhật `api` và chờ `/ready`. Migration lỗi thì pipeline dừng trước bước cập nhật API. Khi chạy mẫu bằng `docker compose up` thủ công, `depends_on: service_completed_successfully` cũng giữ thứ tự này.
- **DB trống:** sau khi xác nhận DB đích, chạy quy trình dưới đây; không cần import riêng.
- **DB đang được sử dụng:** sao lưu và diễn tập khôi phục trước khi deploy migration có thay đổi schema. Nếu schema mới không tương thích với API cũ, dừng API trong cửa sổ bảo trì trước khi chạy workflow.

```sh
docker compose pull api migrate
docker compose run --rm --no-deps migrate migrate_database migrations
docker compose up -d --wait api
```

Sau deploy, kiểm tra `docker compose ps api` và `curl --fail http://127.0.0.1:3000/ready` trên VPS (đổi cổng nếu đã chỉnh `HTTP_PORT`).

## Lệnh tắt với Bun

Chạy từ thư mục gốc dự án. Không cần `bun install`. `bun run ready` đọc `APP_HOST`/`APP_PORT` từ `.env` (biến môi trường của tiến trình được ưu tiên hơn); mặc định dùng `127.0.0.1:3000`.

| Khi nào dùng | Lệnh Bun | Lệnh trực tiếp |
|---|---|---|
| Bật API local | `bun run dev` | `cargo run --locked --bin vietgeo_api` |
| Chạy API bản tối ưu | `bun run start` | `cargo run --locked --release --bin vietgeo_api` |
| Kiểm tra API đã sẵn sàng | `bun run ready` | `curl --fail-with-body http://127.0.0.1:3000/ready` (PowerShell: `curl.exe`) |
| Cập nhật schema và nạp danh mục ban đầu | `bun run migrate` | `cargo run --locked --bin migrate_database -- migrations` |
| Xuất JSON hai danh mục | `bun run dataset:export ./exported-catalogs` | `cargo run --locked --bin catalog_data -- export ./exported-catalogs` |
| Kiểm tra nhanh code | `bun run check` | `cargo check --locked --all-targets --target-dir target/check` |
| Kiểm tra định dạng | `bun run fmt:check` | `cargo fmt --all -- --check` |
| Chạy Clippy như CI | `bun run lint` | `cargo clippy --locked --all-targets --all-features -- -D warnings` |
| Chạy test không cần PostgreSQL riêng | `bun run test` | `cargo test --locked --all-features` |
| Build release mà không chạy API | `bun run build` | `cargo build --locked --release` |
| Đo API đang chạy | `bun run bench [<url> [<case>...]]` | `bun scripts/bench.js [<url> [<case>...]]` |

`bun run check` dùng thư mục build riêng để tránh lỗi khóa tệp trên Windows khi dùng chung với `dev` hoặc `test`. Không cần đặt `CARGO_TARGET_DIR`.

### Đồng bộ Postman local

Cấp `POSTMAN_API_KEY`, `POSTMAN_COLLECTION_ID` và `POSTMAN_FOLDER_ID` qua biến môi trường của terminal hoặc `.env` cục bộ. Biến của terminal được ưu tiên; không lưu API key vào Git. Các ID xác định collection và folder **Đơn vị hành chính** cần cập nhật.

```powershell
bun run postman:sync --dry-run
bun run postman:sync
bun run postman:watch
```

`postman:sync --dry-run` liệt kê các endpoint trong OpenAPI mà không đọc thông tin kết nối Postman hay gửi request; không so sánh với collection từ xa. `postman:sync` chạy một lần; `postman:watch` đồng bộ ngay khi khởi động rồi theo dõi thay đổi của `docs/api/openapi.yaml` cho đến khi nhấn `Ctrl+C`. Chỉ dùng một tiến trình đồng bộ cho cùng folder. Thêm endpoint vào OpenAPI với tag `Administrative units` và `summary` tiếng Việt. Script chỉ thêm request còn thiếu theo phương thức và mẫu đường dẫn; không ghi đè hoặc xóa request đã lưu.

## Nạp và xuất dữ liệu

Chạy các lệnh từ thư mục gốc, sau migrations, với `DATABASE_URL` của PostgreSQL đích. CLI chỉ dùng tệp cục bộ và PostgreSQL; không tải dữ liệu từ website nguồn. Lệnh nạp cần kết nối PostgreSQL trực tiếp có quyền ghi; lệnh xuất cần quyền đọc DB và quyền ghi tệp. API không chạy migration hoặc import khi khởi động.

Không cần lệnh seed riêng. `bun run migrate` chạy toàn bộ `migrations/` theo số phiên bản: tạo schema, nạp dữ liệu chuyển đổi (`0014`), rồi nạp danh mục v1 (`0015`) và v2 (`0016`). Hai migration danh mục chỉ nạp khi bảng đơn vị tương ứng còn trống.

Bộ tệp này dành cho DB mới hoặc DB có lịch sử tương thích qua `0014`. Không dùng để nâng cấp tại chỗ DB đã chạy seed `0020`–`0021` từ thư mục cũ, hoặc DB đã dùng `0015` cho schema địa chỉ. SQLx sẽ từ chối lịch sử khác; không sửa `_sqlx_migrations` để vượt kiểm tra.

Định dạng JSON dành cho nhập/xuất dùng cùng bảy trường với hai bảng đơn vị PostgreSQL. Chỉ v2 có trường bổ sung:

| Tệp nhập/xuất | Trường bổ sung |
|---|---|
| `v1/{provinces,districts,wards}.json` | Không có |
| `v2/provinces.json` | `reported_child_count` — tổng số xã, phường và đặc khu trực thuộc theo nguồn |
| `v2/wards.json` | `postal_code`, `area_km2`, `reported_population`, `source_citation` |

| Trường chung | Ý nghĩa |
|---|---|
| `level` | Cấp trong danh mục: v1 tỉnh/huyện/xã `1/2/3`; v2 tỉnh/xã `1/2` |
| `code` | Mã chính thức dạng chuỗi, giữ số `0` đầu: tỉnh 2, huyện 3, xã 5 chữ số |
| `name` | Tên hiển thị ngắn, ví dụ `Ba Đình` |
| `full_name` | Tên gồm danh xưng, ví dụ `Phường Ba Đình` |
| `type` | Khóa loại trong [v1](docs/api/v1.md#đơn-vị-và-tra-cứu) hoặc [v2](docs/api/v2.md#tra-cứu), ví dụ `ward` |
| `parent_code` | Mã đơn vị cấp trên trực tiếp; bắt buộc ghi `null` ở cấp tỉnh |
| `slug` | Sinh từ `name`: viết thường, bỏ dấu và ký tự đặc biệt, dùng `-` giữa từ; không phải khóa duy nhất |

`area_km2` là số JSON; `reported_population` là số nguyên hoặc `null` nếu nguồn không cung cấp. `source_citation` giữ trích dẫn gốc; với phường được thành lập từ xã năm 2026, nghị quyết hiện hành đứng trước trích dẫn gốc, ngăn cách bằng dấu chấm phẩy. Các khóa nội bộ như `id` không được đưa vào dataset. API công khai giữ nguyên.

Xem [báo cáo kiểm toán dữ liệu](docs/data-audit.md) để biết nguồn v2, mốc bao phủ văn bản của dữ liệu gốc và kết quả đối chiếu với Cục Thống kê.

### Nạp danh mục từ JSON bên ngoài

Chỉ dùng khi chủ động thay danh mục hiện có trên DB đã chạy migrations. Nếu dùng dữ liệu có sẵn trong dự án, chỉ cần `bun run migrate`.

```sh
cargo run --locked --bin catalog_data -- import-all ./catalog-export
```

PostgreSQL thay toàn bộ v1 rồi v2, mỗi danh mục trong một giao dịch riêng. Nếu v2 thất bại, v1 đã commit vẫn được giữ và v2 không đổi. Các mảng đầu vào phải có dữ liệu; với v2, `reported_child_count` phải khớp số đơn vị trực thuộc từng tỉnh. PostgreSQL tự tính `slug` và lệnh nhập từ chối dữ liệu nếu thiếu hoặc sai slug. Khi sửa `name` trong JSON, tính lại slug bằng `SELECT public.administrative_unit_slug('Tên mới');`. API đọc dữ liệu mới sau khi giao dịch commit, không cần khởi động lại.

### Xuất danh mục từ PostgreSQL

Cần nạp đủ hai danh mục trước khi xuất. Chọn một đường dẫn đích **chưa tồn tại**:

```sh
cargo run --locked --bin catalog_data -- export ./exported-catalogs
```

Lệnh đọc cùng một snapshot PostgreSQL, kiểm tra danh mục và số xã báo cáo, rồi chuẩn bị đủ năm tệp JSON (sắp theo mã) ở thư mục tạm cạnh đích trước khi công bố bằng một thao tác đổi tên. Không ghi đè bộ đã công bố, không xuất manifest và không thay đổi DB. Chỉ đưa bộ mới vào quy trình tiêu thụ sau khi lệnh trả thành công. Chọn tên đích mới trong thư mục do bên xuất quản lý; không tạo đường dẫn đó song song từ công cụ khác. Thiếu cấu hình DB làm CLI trả lỗi exit `1` thay vì panic.

### Nâng cấp PostgreSQL

Migration 0006 giữ nguyên danh mục v1 và giữ dữ liệu hiện hành v2 cùng hồ sơ đi kèm, đồng thời chuẩn hóa tên v2. Sau khi commit, các snapshot v2 không hoạt động, các bản ghi đăng ký/audit của cơ chế snapshot cũ và cột URL nguồn tùy chọn cũ `administrative_units.source_url` không còn trong DB live. Trích dẫn văn bản của dữ liệu hiện hành vẫn được giữ. Muốn tra cứu hoặc khôi phục dữ liệu đã bỏ, phải giữ bản sao lưu DB trước migration; JSON xuất từ CLI không thay thế bản sao lưu.

Migration `0011` đồng bộ tên cột với dataset: `type_key` → `type`, `parent_id` → `parent_code`, `reported_ward_count` → `reported_child_count`, và `citation` → `source_citation` trong bảng trích dẫn. Migration giữ nguyên mã, quan hệ cha, định danh nội bộ, hồ sơ bổ sung và `slug` đã sinh từ `0010`; không cần nạp lại dữ liệu chỉ để nâng cấp schema. Dùng binary mới và cập nhật truy vấn SQL bên ngoài ứng dụng. Tệp JSON định dạng cũ không còn được chấp nhận; nếu DB đã chứa danh mục cần giữ, xuất lại sau khi nâng cấp. Xem [schema hiện hành](docs/architecture/api.md#hai-danh-mục-postgresql).

1. Lên lịch cửa sổ bảo trì. Ngừng tiến trình import và mọi ghi khác vào DB; rút lưu lượng và dừng API cũ trước khi áp dụng schema mới. Dùng công cụ PostgreSQL cùng major với máy chủ hoặc bản mới hơn có hỗ trợ máy chủ đó. Chuẩn bị kết nối trực tiếp có quyền đọc toàn bộ DB để sao lưu, và kết nối có quyền DDL để chạy migration.
2. Sao lưu toàn bộ database production bằng `pg_dump` định dạng custom rồi kiểm tra mục lục với `pg_restore --list`. Ví dụ dưới đây dùng dịch vụ libpq `vietgeo-prod` đã cấu hình trỏ đúng DB đích; cấp mật khẩu qua cơ chế xác thực đã cấu hình, không ghi vào lệnh. Dùng tên tệp mới và giữ bản sao ở nơi hạn chế truy cập.
   ```sh
   pg_dump --dbname="service=vietgeo-prod" --format=custom --file="vietgeo-pre-upgrade.dump"
   pg_restore --list "vietgeo-pre-upgrade.dump"
   ```
   Chỉ tiếp tục khi cả hai lệnh thành công và mục lục chứa schema và dữ liệu cần giữ, gồm registry/audit cũ nếu nâng cấp từ trước `0006`. `--list` không kiểm chứng khả năng khôi phục dữ liệu; diễn tập khôi phục vào một DB riêng trước khi nâng cấp production.
3. Với `DATABASE_URL` trỏ đúng DB đã sao lưu, chạy runner sau. Các migration đã phát hành phải giữ nguyên từng byte để khớp checksum SQLx. Nếu checksum lệch, khôi phục đúng artifact cũ, không sửa bản ghi theo dõi hoặc sửa migration đã áp dụng.
   ```sh
   cargo run --locked --bin migrate_database -- migrations
   ```
   Nếu migration 0006 trả `SQLSTATE 23514`, kiểm tra dữ liệu cũ trước khi thử lại: có thể không xác định được danh mục v2 hiện hành, danh mục được chọn không có đơn vị cấp xã, tên cấp xã không có tiền tố hợp lệ, hoặc hồ sơ đi kèm thiếu hay không khớp. Nếu nâng cấp từ trước 0005 và migration 0005 từ chối vì còn lịch sử thay đổi hành chính, lưu trữ riêng và xử lý rõ ràng các bản ghi đó trước khi chạy lại.
4. Xác nhận `0014` (dữ liệu chuyển đổi) và `0015`–`0016` (seed danh mục) trong `_sqlx_migrations` trước khi khởi động API mới. Kiểm tra `/ready` cùng các yêu cầu đại diện của v1, v2 và API chuyển đổi trước khi mở lại lưu lượng. Nếu kết nối mất quanh commit, kiểm tra `_sqlx_migrations` trước khi chạy lại. Runner chỉ tiến, không gỡ các migration đã áp dụng. Nếu DB có migration ngoài bộ hiện tại, không xóa lịch sử theo dõi; khôi phục bản sao lưu phù hợp hoặc dựng lại vào DB riêng và xác minh trước khi chuyển lưu lượng.

## Endpoint

Các endpoint tra cứu dưới đây dùng `GET`. Xem hợp đồng [v1](docs/api/v1.md), [v2](docs/api/v2.md) hoặc [OpenAPI](docs/api/openapi.yaml) để biết cách tra cứu, schema và lỗi.

| Tài nguyên | V1 trước 01/07/2025 | V2 từ 01/07/2025 |
|---|---|---|
| Toàn bộ cây | `/api/v1/` | `/api/v2/` |
| Huyện thuộc tỉnh/thành phố | `/api/v1/p/{code}` | — |
| Xã/phường thuộc huyện | `/api/v1/d/{code}` | — |
| Xã/phường/đặc khu thuộc tỉnh/thành phố | — | `/api/v2/p/{code}` |

Tất cả endpoint v1/v2 trả mảng JSON trực tiếp khi thành công, không phân trang. Các endpoint trả con nhận `{code}` là mã hoặc slug của **đơn vị cha**: theo mã trả các đơn vị con của cha đó sắp theo mã tăng dần; theo slug có thể khớp nhiều cha và trả hợp nhất các đơn vị con, sắp theo mã tăng dần; cha không khớp trả `404`, cha tồn tại nhưng không có con trả `[]`. Không còn endpoint trả chi tiết một đơn vị. Các endpoint danh sách cũ `/api/v1/{p,d,w}/`, `/api/v2/{p,w}/` và chi tiết cấp xã `/api/v1/w/{code}`, `/api/v2/w/{code}` đã bị bỏ và trả `404`. Đơn vị có `code`, `name`, `full_name`, `type`, `slug`; nhánh cây có thêm mảng con tương ứng. Chuỗi cha vẫn tra qua `/api/v1/d/{code}/path`, `/api/v1/w/{code}/path`, `/api/v2/w/{code}/path`.

Mọi endpoint danh mục chỉ nhận query `?local=vn|en` (query khác hoặc trùng trả `400`). Bỏ `local` tương đương `local=vn`: giữ nguyên mã, tên và slug. **Giá trị `type` mặc định nay là nhãn tiếng Việt** (ví dụ `Phường` thay vì `ward`), không đổi tên trường JSON. `local=en` trả tên và nhãn loại tiếng Anh, tạo slug từ tên tiếng Anh. Tệp dataset vẫn dùng khóa kỹ thuật như `ward`.

Các đường dẫn dùng chung: `/` (phản hồi tương thích, `data: "VietGeo Api"`), `/health` (liveness), `/ready` (readiness cho cả hai danh mục), `/docs` và `/openapi.yaml`.

[Chuyển đổi địa chỉ có căn cứ](docs/api/conversion.md): `POST /api/cv/old-to-new` và `POST /api/cv/new-to-old` chỉ trả mảng địa chỉ đích cho API gateway (trạng thái ở header `X-Conversion-Status`). Cả hai nhận `local=vn|en` và mã hành chính dạng chuỗi trong body JSON; không tự chọn đích cho xã bị chia.

## Cấu hình và vận hành

- **Log:** terminal `stderr` và `logs/vietgeo-api`; `LOG_LEVEL=trace|debug|info|warn|error`. Access logs có target `vietgeo_api::access`; PowerShell: `Get-Content logs/vietgeo-api -Wait | Select-String 'vietgeo_api::access'`. Tra lỗi theo `X-Request-ID`. Rotation theo `LOG_MAX_SIZE_MB` (mặc định 10 MiB, giữ nguyên dòng cắt ngưỡng), lưu `LOG_MAX_FILES` file tính cả file active; archive có đuôi thời gian. Mỗi process dùng thư mục log riêng. `Ctrl+C`/Unix `SIGTERM` dừng nhận request, drain và flush log.
- **PostgreSQL:** là nguồn dữ liệu của mọi endpoint danh mục. Giới hạn pool, timeout kết nối lúc khởi động và timeout lấy kết nối từ pool được cấu hình riêng. Nếu không kết nối được lúc khởi động, API thoát; kiểm tra service, host/port, role và `DATABASE_URL`. Với lỗi `FATAL: password authentication failed for user "..."`, kiểm tra mật khẩu và URL-encoding trong `DATABASE_URL`; thử kết nối bằng `psql -h <host> -U <role> -d <database> -c 'SELECT 1'`. Nếu DB mất trong khi chạy, `/health` vẫn trả `200` và `/ready` trả `503 NOT_READY`. `/ready` cũng trả `503 NOT_READY` nếu chưa có dữ liệu v1 hoặc v2.
- **Snapshot danh mục trong RAM:** khi bật cache, tree/children/path của v1/v2 ở cả `vn` và `en` đọc từ snapshot bất biến, không chạy SQL cho từng request. `CATALOG_REFRESH_INTERVAL_MS=1000` gom kiểm tra `MAX(id)` theo từng phiên bản; dữ liệu sau import có thể trễ tối đa khoảng interval cộng thời gian nạp. Đặt interval `0` để kiểm tra generation mỗi request. `CATALOG_CACHE_TTL_SECONDS=300`; đặt `0` để tắt snapshot và đọc trực tiếp PostgreSQL. Không phục vụ snapshot cũ khi lần kiểm tra/nạp DB thất bại; xem [kiến trúc cache](docs/architecture/api.md#đường-đọc-và-hiệu-năng) khi cập nhật SQL trực tiếp hoặc phục hồi DB.
- **Rate limit:** `RATE_LIMIT_REQUESTS_PER_SECOND=10`, `RATE_LIMIT_BURST_SIZE=20`; một bucket mỗi IP trên mỗi instance. `/health` và `/ready` không tính quota; reverse proxy nên giới hạn quyền gọi `/ready` nếu không cần công khai. Nhiều instance: áp dụng ngân sách toàn cụm tại gateway. `TRUSTED_PROXY_CIDRS` mặc định rỗng; chỉ cấu hình các proxy do mình kiểm soát. Proxy ở biên phải loại bỏ XFF do client gửi và thiết lập IP đã xác thực; proxy nội bộ có thể nối thêm hop của mình. API không tin `CF-Connecting-IP` trực tiếp.
- **HTTP:** `HTTP_MAX_IN_FLIGHT` giới hạn số request đang xử lý mỗi instance (mặc định 128). Hết slot trả ngay `503 SERVER_BUSY` và `Retry-After: 1`, không xếp hàng. `/health` bỏ qua giới hạn này; `/ready` có bốn slot riêng. `HTTP_REQUEST_TIMEOUT_MS` và `HTTP_MAX_BODY_BYTES` giới hạn xử lý và body. `CORS_ALLOWED_ORIGINS` chỉ nhận danh sách origin HTTP(S) chính xác, không wildcard/credential. Access log không ghi raw query, body hoặc header bí mật.

### Xem thống kê cache RAM

Không dùng Redis Insight. Đọc mục `cache` của file giám sát (đường dẫn dưới đây dùng `LOG_DIRECTORY=logs` mặc định):

```powershell
(Get-Content .\logs\vietgeo-log-health.json -Raw | ConvertFrom-Json).cache | ConvertTo-Json -Depth 3
```

Có tổng `hits`, `misses`, `hit_rate_percent` và thống kê theo `v1_tree`, `v2_tree`. File cập nhật khoảng một giây khi counter đổi; số liệu reset theo process khi restart. Tỷ lệ là `null` nếu chưa có lượt tra cache. Request đi thẳng DB hoặc cache bị tắt không tính vào tỷ lệ; xem [quy tắc đếm](docs/architecture/api.md#đường-đọc-và-hiệu-năng).

### Benchmark HTTP

Build và chạy binary **release** trên cùng máy/DB cần đo, warm up rồi chạy từng case ở concurrency `1,10,50`. Ví dụ ba lần lặp, mỗi lần 30 giây:

```powershell
$env:BENCH_REPEATS = "3"
bun run bench http://127.0.0.1:3000 v1-tree-vn v2-tree-vn v1-p-children v1-d-children v2-p-children v2-p-slug-children v2-w-path head-v1-tree
```

`bun run bench --list` liệt kê các case. Bỏ URL để dùng `http://127.0.0.1:3000`; bỏ tên case để đo tất cả. Kết quả gồm p50/p95/p99, RPS, số byte body nhận được, lỗi 5xx hoặc lỗi kết nối/đọc body, và lượt 429. Mỗi lượt đo ngừng gửi request mới khi đạt `BENCH_DURATION_MS` (mặc định 30 giây) hoặc `BENCH_MIN_REQUESTS` (mặc định 10.000 lượt gửi); request đang chạy có timeout 15 giây. Khi đo nhanh, giảm hai ngưỡng này và đặt `BENCH_CONCURRENCY=1`, `BENCH_WARMUP_MS=0`. Giữ nguyên rate limit/access log khi đo để đối chiếu production; không so số đo debug với release hoặc với cấu hình DB khác.

### Trước khi mở public

Compose VPS không cấu hình ingress. Giữ HTTP ở loopback hoặc trên mạng riêng có firewall. Nếu mở Internet, dùng TLS và giới hạn kết nối/timeout ở ingress do bạn quản lý; proxy phải đặt lại `X-Forwarded-For` nếu dùng IP client để tính quota.

Giữ PostgreSQL ở mạng riêng. Với nhiều replica, giữ tổng `số replica × DATABASE_MAX_CONNECTIONS` dưới ngân sách kết nối DB sau khi trừ phần dành cho nhập dữ liệu và quản trị. Giữ rate limit ứng dụng; chỉ thêm quota toàn cụm khi đã chọn nơi áp quota và xác minh IP thật.

Đo p95/p99, tỷ lệ `429`/`503`/`504`, acquire pool và tải PostgreSQL với hỗn hợp tra mã, tìm tên và tải cây. Không tăng đồng thời chỉ để giảm `503` nếu p99/acquire đang tăng. Cảnh báo khi `logs/vietgeo-log-health.json` không cập nhật quá 20 s, `queue_full`, `io_errors` hoặc `lost` tăng. `queue_full` nghĩa là producer đã phải chờ, **không** có nghĩa mất log. Chỉ số riêng cho mỗi sink và reset theo PID. Giữ ngân sách shutdown hữu hạn ở supervisor; khi sink treo hoặc process bị kill không thể bảo đảm flush. Chỉ tắt access log ở origin khi đã quyết định ingress có đủ dữ kiện thay thế.

Xem [báo cáo rehearsal production readiness](docs/production-readiness.md) để tham khảo số đo và các giới hạn chưa kiểm chứng trên VPS thực tế.

## Kiểm tra

```sh
bun run fmt:check
bun run check
bun run lint
bun run test
```

Acceptance test PostgreSQL dùng **database mới, riêng biệt**, tên `vietgeo_verify`, trên một IP loopback tường minh. Tạo thư mục tạm bên ngoài repo, cấu hình `VIETGEO_TEST_DATABASE_URL` và `VIETGEO_TEST_SCRATCH`. Không dùng database project. Chạy:

```sh
cargo test --locked --test postgres_dataset -- --ignored --test-threads=1 --nocapture
```

## Cấu trúc

- `src/modules/`: `router.rs` ghép API danh mục (`catalog/`), chuyển đổi (`conversion/`), trạng thái (`health/`) và tài liệu (`documentation/`).
- `src/server.rs`, `config/`, `database/`, `logging/`: vòng đời tiến trình, cấu hình, kết nối và quan sát.
- `src/middleware/`, `response/`: chính sách HTTP và phản hồi lỗi dùng chung.
- `src/bin/`, `scripts/`: lệnh vận hành, nhập/xuất, đồng bộ Postman và benchmark.
- `migrations/`: toàn bộ lịch sử SQLx, gồm cả cấu trúc và dữ liệu ban đầu. Không đổi tiền tố phiên bản hoặc nội dung SQL đã áp dụng.
- `tests/postgres_dataset/`: các kịch bản acceptance, chạy qua `tests/postgres_dataset.rs`.

Xem [bản đồ vị trí cần sửa theo từng chức năng](docs/architecture/api.md#sửa-api-ở-đâu).

## Giấy phép dữ liệu

### V2 — Địa Chỉ Việt (CC BY 4.0)

Nguồn dữ liệu gốc: [Dữ liệu mở đơn vị hành chính Việt Nam – Địa Chỉ Việt](https://diachiviet.com/du-lieu-mo/), [bản phân phối](https://github.com/HuyChuong/vietnam-administrative-units), cấp phép [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). VietGeo chuẩn hóa dữ liệu, đối chiếu tên và trích dẫn với [danh mục của Cục Thống kê](https://danhmuchanhchinh.nso.gov.vn/Default.aspx), rồi nhập dữ liệu vào PostgreSQL. Việc ghi nhận nguồn không ngụ ý nhà cung cấp chứng thực VietGeo.

Văn bản quy phạm pháp luật và văn bản hành chính không thuộc đối tượng bảo hộ quyền tác giả (Điều 15 Luật Sở hữu trí tuệ).

