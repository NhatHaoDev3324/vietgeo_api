# VietGeo API

Read-only REST API for Vietnamese administrative unit directories:

- **v1** — province → district → ward model (before 01/07/2025)
- **v2** — province → ward model (from 01/07/2025)

Stack: Rust (2024 edition), Tokio, Axum, SQLx, PostgreSQL, `tracing`.  
License: see [Data License](#data-license).

Source and terms: GitHub repository [NhatHaoDev3324/vietgeo_api](https://github.com/NhatHaoDev3324/vietgeo_api).

## Development setup

1. Install stable Rust (edition 2024; CI runs on Rust 1.100) and PostgreSQL 16+. On Windows use Rust MSVC with Visual Studio Build Tools. `cargo fetch --locked` downloads locked dependencies. Bun is optional for shortcut commands.
2. Run PostgreSQL, create database `vietgeo` and an access role. For a fresh local setup you can run these `psql` statements as a superuser:
   ```sql
   CREATE ROLE vietgeo LOGIN;
   \password vietgeo
   CREATE DATABASE vietgeo OWNER vietgeo;
   ```
   Do not re-run role/database creation if they already exist. In production use separate roles: schema owner, importer with write, API read-only. Use separate connections with TLS `sslmode=verify-full` against the DB CA.
3. Copy [`.env.example`](.env.example) to `.env` if needed and fill in `DATABASE_URL` (URL-encode special characters in the password). The API reads `.env` from the current working directory. Process environment variables override `.env`; in production variables can be injected without a file. Never commit secrets to Git.
4. Run migrations with a direct PostgreSQL connection, not through a transaction pooler. The command loads v1 and v2 if their directories are empty. For production upgrades, see [PostgreSQL upgrade](#postgresql-upgrade) before running:
   ```sh
   cargo run --locked --bin migrate_database -- migrations
   ```
5. Run the API:
   ```sh
   cargo run --locked --bin vietgeo_api
   ```
   The API listens on `http://127.0.0.1:3000` by default (change the port with `APP_PORT` in `.env`): [Swagger UI](http://127.0.0.1:3000/docs), [liveness](http://127.0.0.1:3000/health), [readiness](http://127.0.0.1:3000/ready). On Windows, if the linker cannot write to `target`, set `$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'VietGeo\cargo-target'` before Cargo commands.

## Docker Compose

Requires Docker Engine/Docker Desktop running, Compose v2 with `--wait`, and BuildKit. The image is a Rust release multi-stage build; the Debian runtime container runs UID/GID `10001`, not root. Compose publishes only the API at `127.0.0.1:3000`; PostgreSQL is not published. Do not expose the API HTTP directly to the Internet.

### Prepare configuration and secrets

Copy `.env.docker.example` to `.env.docker`. Always pass `--env-file .env.docker` so Compose does not read the native `.env`. This file contains configuration/paths only; it does not need `DATABASE_URL` or passwords. Two passwords are read from Docker secrets as files; they are plaintext files on the host, not an encrypted secret store.

Linux/macOS, generate new random passwords for a **new database**:

```sh
cp .env.docker.example .env.docker
umask 077
mkdir -p secrets
openssl rand -hex 32 > secrets/postgres_password
openssl rand -hex 32 > secrets/api_password
```

On Docker Engine Linux rootful, file-based Compose secrets keep the host file permissions: ensure UID `10001` can read both files, e.g. `sudo chown 10001:10001 secrets/postgres_password secrets/api_password` and `sudo chmod 0400 secrets/postgres_password secrets/api_password`. Do not make them world-readable. Docker rootless/user-namespace requires corresponding UID mapping; do not blindly apply host UIDs.

Windows PowerShell, without printing passwords to the terminal:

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

Restrict ACLs on the `secrets` folder for the runtime account on Windows. Do not re-run password generation on a database in use. The init script runs only when the PostgreSQL volume is empty; changing the file does not change the role password in the DB. The entrypoint URL-encodes credentials when creating connections; secrets are not baked into the image or passed via build args.

### Startup and run

The commands below are for a **new Compose database**, not production upgrades:

```sh
docker compose --env-file .env.docker config --quiet
docker compose --env-file .env.docker build
docker compose --env-file .env.docker up -d --wait db
docker compose --env-file .env.docker run --rm migrate
docker compose --env-file .env.docker up -d --wait api
```

`migrate` and `catalog` are one-shot services in profile `tools`; run services explicitly without enabling the profile. The API does not migrate or import on restart. The PostgreSQL init script creates role `vietgeo_api` with read-only access; tables are owned by migrations run afterwards. The CLI uses a separate owner credential.

The image has a `/ready` healthcheck; the API is not healthy until migration and loading of both directories complete. After initialization, use `docker compose --env-file .env.docker up -d --wait` to start again without reloading data.

Compose creates network `vietgeo_network` for the whole stack; API, migration, and importer connect to PostgreSQL via `db:5432`. If you run another separate stack on the same host, set `VIETGEO_NETWORK` to a different name to avoid network conflicts.

### Logs, cache, and data export in container

```sh
docker compose --env-file .env.docker ps
docker compose --env-file .env.docker logs --tail 100 api
docker compose --env-file .env.docker exec api cat /app/logs/vietgeo-log-health.json
```

Named volumes keep PostgreSQL, logs/statistics, and export data. Cache stays in RAM and resets on restart; hit/miss counters are in the `cache` section of the monitor file. `docker compose down` keeps volumes; **do not use `down -v` on a database you need to keep**.

Export to a new path in the volume, then copy to host:

```sh
docker compose --env-file .env.docker run --name vietgeo-export catalog export /exports/catalog-001
docker cp vietgeo-export:/exports/catalog-001 ./exported-catalogs
docker rm vietgeo-export
```

Choose a new container/destination for the next export; do not overwrite the source JSON. Before upgrading a database in use, perform [backup/restore and a maintenance window](#postgresql-upgrade); do not modify old migrations. When releasing an image, use a dedicated tag and save the verified image digest; the base tag receives patches, so a rebuild may pull a newer patched image.

If you use a separate reverse proxy on the host, the peer API may see the Docker gateway address rather than `127.0.0.1`. Set `TRUSTED_PROXY_CIDRS` only to actual proxy addresses you have verified, not the entire network. `HTTP_PORT` changes only the host port; inside the container it remains `3000`. This Compose setup is for a single API instance.

## Software release process

Only `main` is the release branch. Create feature or bugfix branches, commit using [Conventional Commits](https://www.conventionalcommits.org/), then open a PR to `main`. Do not use `patch`, `minor`, or `major` branches to select versions; do not edit version directly in `Cargo.toml`.

| Prefix | Version bump |
|---|---|
| `feat:` | MINOR, even at `0.x` |
| `fix:`, `perf:` | PATCH |
| `docs:`, `refactor:`, `test:`, `chore:`, `ci:`, `build:`, `style:`, `revert:` | No automatic release |
| `feat!:`, `fix!:`, or footer `BREAKING CHANGE:` | MAJOR per project convention; note the `0.x` exception below |

A scope may be added, e.g. `fix(catalog): handle missing parent codes`. CI checks PR titles. If squashing a PR normally, keep the correct prefix in the final commit title and keep the footer if present. API contract changes that are incompatible must have a `BREAKING CHANGE:` footer describing impact and migration.

1. Merge the PR after `verify` passes. On `main`, [release-plz](.github/workflows/release-plz.yml) prepares or updates a Release PR labeled `release`, with `Cargo.toml`, `Cargo.lock`, and `CHANGELOG.md` as needed. `scripts/release-pr.py` also syncs `sdk/rust/Cargo.toml`, `sdk/rust/Cargo.lock`, and `sdk/js/package.json` to the Release PR version; CI rejects any mismatch with the root `Cargo.toml`. The bot groups source branches by version, e.g. `origin/release/v0.4.0/release-plz-2026-12-19T02-57-45Z`. Do not use this pattern for manually created branches. If the expected version changes, the bot creates a replacement Release PR in the new group and closes the old one.
2. Review version and changelog. If GitHub shows **Approve workflows to run** on a bot-created PR, approve it to run CI; do not skip the `verify` check. After CI passes, use **Create a merge commit** for the Release PR.
3. Merge the Release PR only when ready to release. release-plz creates tag `vX.Y.Z` and a GitHub Release from the corresponding commit; it does not publish to crates.io.

release-plz 0.5.0 applies Cargo rules for breaking changes at `0.x`, so it does not automatically bump `0.x` to `1.0.0`. For the first breaking change, **do not merge the Release PR if version is still `0.x`**. Use `release-plz set-version 1.0.0` on a separate branch and include the `Cargo.toml`/`Cargo.lock` changes in an approved PR to `main`; keep `CHANGELOG.md` unchanged so the bot updates it in the `v1.0.0` Release PR. Do not change version directly on the Release PR branch. From `1.0.0`, breaking changes are automatically MAJOR. This is software version; changing it does not change `/api/v1` or `/api/v2`. Change the endpoint version only when there is a decision to change the API contract.

**GitHub setup:** In **Settings → Actions → General → Workflow permissions**, enable **Allow GitHub Actions to create and approve pull requests**. Default **Read repository contents and packages permissions** is sufficient: workflows get separate write permissions for the two release jobs. Create the `release` label if it does not exist. In **Settings → Branches** or **Rulesets**, protect `main`: require PR and successful `verify` check from GitHub Actions, require branch to be up to date before merging, and do not allow direct push bypass. Keep **Allow merge commits** for merging Release PRs.

Locally you can install `cargo install --locked --version 0.5.0 release-plz` and run `release-plz --version`. To preview without creating PR, tag, or release, run `release-plz update` in a **temporary clone with full history and tags**: the command edits files in the clone without pushing.

## Deploy via GitHub Actions and Docker Hub

The [CI workflow](.github/workflows/ci.yml) checks format, Clippy, tests, and release build on PRs to `main` and pushes to `main`. Acceptance tests run with a separate PostgreSQL; Redis is not needed. The [Deploy VietGeo workflow](.github/workflows/deploy.yml) runs only after CI succeeds on a push to `main`, or manually on `main` after re-checking CI. The workflow pushes image `sha-<commit>` for `linux/amd64` to Docker Hub, then deploys by digest via SSH as user `nhathao` into `~/nhathaodev/vietgeo`. Check `uname -m` on the VPS: this configuration is for `x86_64`. Nginx is not installed or configured.

### GitHub and SSH setup

1. Create a repository on Docker Hub. In GitHub **Settings → Secrets and variables → Actions**, add variable `DOCKERHUB_REPOSITORY=<namespace>/<repository>` and secrets `DOCKERHUB_USERNAME`, `DOCKERHUB_TOKEN`; the token needs push permission for this repository.
2. Create GitHub environment **`production`**. Add variables `DEPLOY_HOST` (IP/DNS reachable by the runner), `DEPLOY_PORT` (default `22`), and secrets `DEPLOY_SSH_KEY` (dedicated deploy private key), `DEPLOY_KNOWN_HOSTS` (verified SSH host key line for the server; use `[host]:port` if port is not 22). Deployment approval may be required in the environment. The workflow does not trust unverified host keys.
3. Add the deploy public key to `~/.ssh/authorized_keys` for `nhathao`. The account must run `docker compose version` and Docker without interactive `sudo`; Docker control is equivalent to administrative privileges on the machine, so protect the key. For Docker Hub private repositories, `docker login` on the server under the deploy user using a **read-only** token. If `vix-nuc` is reachable only from LAN, the GitHub runner needs network access to it; do not open SSH publicly just to run workflows.

### Prepare two files on the VPS

In `~/nhathaodev/vietgeo`, **keep existing `docker-compose.yml` and `.env`**. Use the [deploy Compose sample](deploy/docker-compose.yml) to add `api` and `migrate` services referencing `${VIETGEO_IMAGE}`; do not overwrite the original file if it already has PostgreSQL services or configuration you need to keep. The sample does not create a new database. PostgreSQL must be running and reachable from both containers; if DB is in the same Compose, the URL uses the service hostname (e.g. `db`), not `localhost`. Start the DB before running the pipeline; the deploy script does not start or recreate the DB.

Compare the [VPS env sample](deploy/.env.example) with `.env` in `~/nhathaodev/vietgeo` and add only missing variables; **do not overwrite the existing `.env`**. If setting up a new directory without `.env`, copy the sample to `.env`, fill in real values, and restrict read permission (`chmod 600 .env`). Do not commit `.env` to Git. This sample is for the VPS, not a replacement for `.env.docker.example` of local Compose.

The VPS Compose also uses network `vietgeo_network` by default. If you change the network name on a running stack, recreate containers with the new configuration, keeping the PostgreSQL volume. Delete the old network only after the API is healthy and no containers remain connected.

| Variable | Purpose |
|---|---|
| `VIETGEO_IMAGE` | Image with tag `sha-<commit>` or digest when running Compose manually; CI temporarily overrides with the just-built digest without editing `.env`. Update this value if you want manual runs to use the same deployed build. |
| `DATABASE_URL` | API role with read access to directories. |
| `MIGRATION_DATABASE_URL` | Direct connection to the same database with a role that can run migrations. For initial import, this role also needs write permission. |
| `HTTP_BIND`, `HTTP_PORT` | Default `127.0.0.1:3000`. To access from another machine without a proxy, use the LAN IP and limit the firewall; direct HTTP is unencrypted. |

Both Compose samples pass PostgreSQL pool, RAM cache, log, rate limit, HTTP, CORS, and trusted proxy configuration from the env file to the `api` service. `APP_HOST=0.0.0.0`, `APP_PORT=3000`, and `LOG_DIRECTORY=/app/logs` are fixed inside the container to match Docker networking, healthcheck, and log volume; use `HTTP_PORT` to change the host port. The sample has a dedicated DB using password files instead of the two URLs. Do not copy `REDIS_*` or `ACTIVE_SNAPSHOT_TTL_MS` from old configuration; the current version does not read them; use `CATALOG_CACHE_TTL_SECONDS` for the RAM cache.

### Startup order

- **CI/CD:** [deploy/release.sh](deploy/release.sh) pulls the correct image for `migrate` and `api`, runs `migrate_database migrations` until successful, then updates `api` and waits for `/ready`. Migration failure stops the pipeline before updating the API. When running the sample manually with `docker compose up`, `depends_on: service_completed_successfully` keeps this order.
- **Empty DB:** after confirming the target DB, run the procedure below; no separate import needed.
- **Database in use:** back up and rehearse restore before deploying schema-changing migrations. If the new schema is incompatible with the old API, stop the old API in a maintenance window before running the workflow.

```sh
docker compose pull api migrate
docker compose run --rm --no-deps migrate migrate_database migrations
docker compose up -d --wait api
```

After deploy, check `docker compose ps api` and `curl --fail http://127.0.0.1:3000/ready` on the VPS (change port if `HTTP_PORT` was customized).

## Bun shortcut commands

Run from the project root. `bun install` is not needed. `bun run ready` reads `APP_HOST`/`APP_PORT` from `.env` (process environment variables take precedence); default is `127.0.0.1:3000`.

| Use case | Bun command | Direct command |
|---|---|---|
| Start API locally | `bun run dev` | `cargo run --locked --bin vietgeo_api` |
| Run optimized API | `bun run start` | `cargo run --locked --release --bin vietgeo_api` |
| Check API readiness | `bun run ready` | `curl --fail-with-body http://127.0.0.1:3000/ready` (PowerShell: `curl.exe`) |
| Update schema and load initial directories | `bun run migrate` | `cargo run --locked --bin migrate_database -- migrations` |
| Export JSON of both directories | `bun run dataset:export ./exported-catalogs` | `cargo run --locked --bin catalog_data -- export ./exported-catalogs` |
| Import JSON and replace both directories | `bun run dataset:import ./catalog-json` | `cargo run --locked --bin catalog_data -- import-all ./catalog-json` |
| Generate offline SDK snapshots from migrations | `bun run sdk:data:build` | `python scripts/build-offline-sdk-data.py` |
| Test generated SDK snapshots | `bun run sdk:data:test` | `python scripts/test_offline_sdk_data.py` |
| Check both SDKs and their versions | `bun run sdk:check` | `bun run sdk:data:test && bun run sdk:js:check && bun run sdk:rust:check && bun run sdk:version:check` |
| Dry-run both SDK packages | `bun run sdk:package` | `cd sdk/js && npm pack --dry-run` (npm); `cargo package --allow-dirty --manifest-path sdk/rust/Cargo.toml` (Rust, from root) |
| Check SDK version sync | `bun run sdk:version:check` | `python scripts/sync-sdk-version.py --check` |
| Sync SDK versions from root version (release maintainers only) | `bun run sdk:version:sync` | `python scripts/sync-sdk-version.py` |
| Publish npm package | `bun run sdk:js:pub` | `cd sdk/js && npm publish` |
| Publish Rust crate | `bun run sdk:rs:pub` | `cargo publish --locked --manifest-path sdk/rust/Cargo.toml` |
| Quick code check | `bun run check` | `cargo check --locked --all-targets --target-dir target/check` |
| Format check | `bun run fmt:check` | `cargo fmt --all -- --check` |
| Run Clippy like CI | `bun run lint` | `cargo clippy --locked --all-targets --all-features -- -D warnings` |
| Run tests without separate PostgreSQL | `bun run test` | `cargo test --locked --all-features` |
| Build release without running API | `bun run build` | `cargo build --locked --release` |
| Benchmark running API | `bun run bench [<url> [<case>...]]` | `bun scripts/bench.js [<url> [<case>...]]` |
| Sync Postman collection | `bun run postman:sync` | `bun --env-file=.env scripts/sync-postman.js` |
| Watch Postman sync | `bun run postman:watch` | `bun --env-file=.env scripts/sync-postman.js --watch` |

`dataset:import` replaces the complete catalog in the target database; use only with the intended database and a backup. `sdk:data:build` reads repository migrations and writes the same embedded snapshot to both SDKs; it does not read PostgreSQL. `bun run sdk:check` runs snapshot consistency, JS checks, Rust checks, and SDK version consistency. `bun run sdk:package` creates local package previews only; it does not publish. Run `bun run sdk:check` first, then publish with the separate registry command. Only release maintainers should run `bun run sdk:version:sync`; software versions remain managed through the release process. `bun run check` uses a separate build directory to avoid file-lock conflicts on Windows when shared with `dev` or `test`. No need to set `CARGO_TARGET_DIR`.

### Local Postman sync

Provide `POSTMAN_API_KEY`, `POSTMAN_COLLECTION_ID`, and `POSTMAN_FOLDER_ID` via terminal environment variables or a local `.env`. Terminal variables take precedence; do not commit API keys to Git. The IDs identify the **Administrative units** collection and folder and need updating.

```powershell
bun run postman:sync --dry-run
bun run postman:sync
bun run postman:watch
```

`postman:sync --dry-run` lists endpoints in OpenAPI without reading remote Postman info or sending requests; it does not compare with the remote collection. `postman:sync` runs once; `postman:watch` syncs on startup and watches `docs/api/openapi.yaml` for changes until you press `Ctrl+C`. Use only one sync process for the same folder. Add endpoints to OpenAPI with tag `Administrative units` and Vietnamese `summary`. The script only adds missing requests by method and path sample; it does not overwrite or delete saved requests.

## Data loading and export

Run commands from the project root after migrations, using `DATABASE_URL` of the target PostgreSQL. CLI uses only local files and PostgreSQL; it does not download data from source websites. Import needs a direct PostgreSQL connection with write permission; export needs DB read permission and file write permission. The API does not run migration or import on startup.

No separate seed command is needed. `bun run migrate` runs all of `migrations/` by version number: creates schema, loads conversion data (`0014`), then loads v1 (`0015`) and v2 (`0016`) directories. The two directory migrations load only when the corresponding unit table is empty.

This file set is for a new database or a database with compatible history through `0014`. Do not use it for in-place upgrade of databases that already ran seeds `0020`–`0021` from an older directory, or databases that already used `0015` for address schema. SQLx will reject mismatched history; do not modify `_sqlx_migrations` to bypass the check.

The JSON import/export format uses the same seven fields for both PostgreSQL unit tables. v2 has additional fields:

| Import/export file | Additional field |
|---|---|
| `v1/{provinces,districts,wards}.json` | None |
| `v2/provinces.json` | `reported_child_count` — total communes, wards, and special zones directly under the province per source |
| `v2/wards.json` | `postal_code`, `area_km2`, `reported_population`, `source_citation` |

| Common field | Meaning |
|---|---|
| `level` | Directory level: v1 province/district/ward `1/2/3`; v2 province/ward `1/2` |
| `code` | Official code as string, keeping leading zeros: province 2, district 3, ward 5 digits |
| `name` | Short display name, e.g. `Ba Đình` |
| `full_name` | Name including designation, e.g. `Phường Ba Đình` |
| `type` | Type key in [v1](docs/api/v1.md#unit-and-lookup) or [v2](docs/api/v2.md#lookup), e.g. `ward` |
| `parent_code` | Direct parent unit code; required to be `null` at province level |
| `slug` | Generated from `name`: lowercase, remove diacritics and special characters, `-` between words; not a unique key |

`area_km2` is a JSON number; `reported_population` is an integer or `null` if the source does not provide it. `source_citation` keeps the original citation; for wards converted from communes in 2026, the current resolution takes precedence over the original citation, separated by a semicolon. Internal keys such as `id` must not be included in datasets. The public API preserves data as-is.

See the [data audit report](docs/data-audit.md) for v2 sources, coverage milestones of original documents, and cross-check results with the General Statistics Office.

### Import directories from external JSON

Use only when actively replacing an existing directory on a database that has already run migrations. If using data already in the project, `bun run migrate` is sufficient.

```sh
cargo run --locked --bin catalog_data -- import-all ./catalog-export
```

PostgreSQL replaces all of v1 then v2, each directory in a separate transaction. If v2 fails, committed v1 is kept and v2 is unchanged. Input arrays must contain data; for v2, `reported_child_count` must match the number of units directly under each province. PostgreSQL computes `slug` and the import rejects data if slug is missing or incorrect. When fixing `name` in JSON, recompute slug with `SELECT public.administrative_unit_slug('New name');`. The API reads new data after the transaction commits; no restart needed.

### Export directories from PostgreSQL

Both directories must be loaded before export. Choose a destination path that **does not exist**:

```sh
cargo run --locked --bin catalog_data -- export ./exported-catalogs
```

The command reads a single PostgreSQL snapshot, validates directories and ward counts, then prepares all five JSON files (sorted by code) in a temp directory next to the destination before publishing via a single rename. It does not overwrite published sets, does not write a manifest, and does not modify the DB. Only consume the new set after the command succeeds. Choose a new destination in the export-managed directory; do not create that path in parallel from another tool. Missing DB configuration makes the CLI return exit code `1` instead of panicking.

## PostgreSQL upgrade

Migration `0006` keeps v1 directory data and keeps current v2 data with accompanying profiles, while normalizing v2 names. After commit, v2 snapshots no longer work, old snapshot registry/audit records, and the old optional source URL column `administrative_units.source_url` no longer exist in the live DB. Text citations of current data are retained. To look up or restore discarded data, you must keep a DB backup before migration; CLI JSON export is not a substitute for backup.

Migration `0011` syncs column names with the dataset: `type_key` → `type`, `parent_id` → `parent_code`, `reported_ward_count` → `reported_child_count`, and `citation` → `source_citation` in the citation table. Migration keeps codes, parent relationships, internal identifiers, supplemental records, and `slug` generated from `0010`; no data reload needed for schema upgrade only. Use the new binary and update external SQL queries. Old-format JSON files are no longer accepted; if the DB contains directories you want to keep, re-export after upgrade. See [current schema](docs/architecture/api.md#two-postgresql-directories).

1. Schedule a maintenance window. Stop import processes and all other DB writes; drain traffic and stop the old API before applying the new schema. Use a PostgreSQL tool of the same major version as the server, or newer with support for that server. Prepare a direct connection with full DB read access for backup, and a connection with DDL permission to run migrations.
2. Back up the entire production database with `pg_dump` custom format and verify the table of contents with `pg_restore --list`. The example below uses libpq service `vietgeo-prod` already configured to point to the target DB; provide the password via the configured authentication mechanism, not in the command. Use a new file name and keep the backup in a restricted-access location.
   ```sh
   pg_dump --dbname="service=vietgeo-prod" --format=custom --file="vietgeo-pre-upgrade.dump"
   pg_restore --list "vietgeo-pre-upgrade.dump"
   ```
   Continue only when both commands succeed and the table of contents contains schema and data to keep, including old registry/audit if upgrading from before `0006`. `--list` does not verify restoreability; rehearse restore on a separate DB before upgrading production.
3. With `DATABASE_URL` pointing to the backed-up DB, run the runner below. Released migrations must remain byte-for-byte identical to match SQLx checksums. If checksums diverge, restore the old artifact exactly; do not edit migration records or applied migrations.
   ```sh
   cargo run --locked --bin migrate_database -- migrations
   ```
   If migration `0006` returns `SQLSTATE 23514`, check old data before retrying: current v2 directory may be undetermined, the selected directory may have no ward-level units, ward-level names may lack valid prefixes, or accompanying profiles may be missing or mismatched. If upgrading from before `0005` and migration `0005` rejects due to remaining administrative change history, archive and handle those records explicitly before retrying.
4. Confirm `0014` (conversion data) and `0015`–`0016` (directory seed) in `_sqlx_migrations` before starting the new API. Check `/ready` and representative v1, v2, and conversion requests before reopening traffic. If connection is lost around commit, check `_sqlx_migrations` before rerunning. The runner only moves forward; it does not revert applied migrations. If the DB has migrations outside the current set, do not delete tracking history; restore a suitable backup or rebuild into a separate DB and verify before switching traffic.

## Endpoints

The lookup endpoints below use `GET`. See contracts [v1](docs/api/v1.md), [v2](docs/api/v2.md), or [OpenAPI](docs/api/openapi.yaml) for lookup methods, schemas, and errors.

| Resource | V1 before 01/07/2025 | V2 from 01/07/2025 |
|---|---|---|
| Full tree | `/api/v1` | `/api/v2` |
| Flat province/city list | `/api/v1/p` | `/api/v2/p` |
| Districts under province | `/api/v1/d/{code}` | — |
| Wards under district | `/api/v1/w/{code}` | — |
| Wards under province | — | `/api/v2/w/{code}` |

Tree and list endpoints return a plain JSON array on success, without pagination. Province lists return all provinces and cities sorted by code, without child units. `/api/v1/d/{code}` accepts a province code or slug and returns its districts sorted by code. `/api/v1/w/{code}` accepts a district code or slug and returns its wards sorted by code. `/api/v2/w/{code}` accepts a province code or slug and returns its wards sorted by code (v2 rỗng trả `503`). A shared slug returns merged results. A missing parent returns `404`, while a parent with no children returns `[]`. Units have `code`, `name`, `full_name`, `type`, `slug`; tree branches additionally have a children array. Parent chains at `/api/v1/d/{code}/path`, `/api/v1/w/{code}/path`, and `/api/v2/w/{code}/path` return a single JSON object, not an array.

The old tree URLs with a trailing slash and `/api/v1/p/{code}` and `/api/v2/p/{code}` return `404`. To retrieve a province's children, call `/api/v1/d/{code}` for districts or `/api/v2/w/{code}` for wards.

All directory endpoints accept only query `?local=vn|en` (other or duplicate query returns `400`). Omitting `local` equals `local=vn`: keeps code, name, and slug. The default `type` value is now the **Vietnamese label** (e.g. `Phường` instead of `ward`), without changing JSON field names. `local=en` returns English names and type labels, generating slugs from English names. Dataset files still use technical keys such as `ward`.

Common paths: `/` (compatible response, `data: "VietGeo Api"`), `/health` (liveness), `/ready` (readiness for both directories), `/docs` and `/openapi.yaml`.

[Address conversion with basis](docs/api/conversion.md): `POST /api/cv/old-to-new` and `POST /api/cv/new-to-old` return only an array of target addresses for API gateway (status in header `X-Conversion-Status`). Both accept `local=vn|en` and administrative codes as strings in JSON body; they do not automatically select a target for split wards.

## Configuration and operations

- **Logs:** terminal `stderr` and `logs/vietgeo-api`; `LOG_LEVEL=trace|debug|info|warn|error`. Access logs use target `vietgeo_api::access`; PowerShell: `Get-Content logs/vietgeo-api -Wait | Select-String 'vietgeo_api::access'`. Trace errors by `X-Request-ID`. Rotation per `LOG_MAX_SIZE_MB` (default 10 MiB, keeps cutoff line intact), keeps `LOG_MAX_FILES` files including the active file; archives have timestamp suffixes. Each process uses a separate log directory. `Ctrl+C`/Unix `SIGTERM` stops accepting requests, drains, and flushes logs.
- **PostgreSQL:** is the data source for all directory endpoints. Pool limits, startup connection timeout, and pool acquire timeout are configured separately. If it cannot connect at startup, the API exits; check service, host/port, role, and `DATABASE_URL`. For `FATAL: password authentication failed for user "..."`, check the password and URL encoding in `DATABASE_URL`; try connecting with `psql -h <host> -U <role> -d <database> -c 'SELECT 1'`. If the DB is lost while running, `/health` still returns `200` and `/ready` returns `503 NOT_READY`. `/ready` also returns `503 NOT_READY` if v1 or v2 data is not loaded.
- **Directory snapshot in RAM:** when cache is enabled, v1/v2 tree/children/path in both `vn` and `en` read from immutable snapshots, not SQL per request. `CATALOG_REFRESH_INTERVAL_MS=1000` batches `MAX(id)` checks per version; data after import may be delayed by up to interval plus load time. Set interval `0` to check generation on every request. `CATALOG_CACHE_TTL_SECONDS=300`; set `0` to disable snapshot and read PostgreSQL directly. Stale snapshots are not served when DB check/load fails; see [cache architecture](docs/architecture/api.md#read-path-and-performance) when updating SQL directly or restoring DB.
- **Rate limit:** `RATE_LIMIT_REQUESTS_PER_SECOND=10`, `RATE_LIMIT_BURST_SIZE=20`; one bucket per IP per instance. `/health` and `/ready` do not count quota; a reverse proxy should limit access to `/ready` if not public. Multiple instances: apply cluster-wide budget at the gateway. `TRUSTED_PROXY_CIDRS` defaults to empty; configure only proxies you control. Edge proxy must strip client-sent XFF and set authenticated IP; internal proxies may append their own hop. API does not trust `CF-Connecting-IP` directly.
- **HTTP:** `HTTP_MAX_IN_FLIGHT` limits concurrent requests per instance (default 128). When slots are exhausted, returns `503 SERVER_BUSY` immediately with `Retry-After: 1`, no queuing. `/health` bypasses this limit; `/ready` has four dedicated slots. `HTTP_REQUEST_TIMEOUT_MS` and `HTTP_MAX_BODY_BYTES` limit processing and body. `CORS_ALLOWED_ORIGINS` accepts only exact HTTP(S) origin lists, no wildcard/credentials. Access log does not record raw query, body, or secret headers.

### View RAM cache statistics

Do not use Redis Insight. Read the `cache` section of the monitor file (paths below use default `LOG_DIRECTORY=logs`):

```powershell
(Get-Content .\logs\vietgeo-log-health.json -Raw | ConvertFrom-Json).cache | ConvertTo-Json -Depth 3
```

Total `hits`, `misses`, `hit_rate_percent`, and per-endpoint stats such as `v1_tree`, `v2_tree`. File updates about one second when counters change; rates reset per process on restart. Rate is `null` if no cache hits yet. Direct DB requests or disabled cache do not count toward the rate; see [counting rules](docs/architecture/api.md#read-path-and-performance).

### HTTP benchmark

Build and run the **release** binary on the same machine/DB to measure, warm up, then run each case at concurrency `1,10,50`. Example: three repeats, 30 seconds each:

```powershell
$env:BENCH_REPEATS = "3"
bun run bench http://127.0.0.1:3000 v1-tree-vn v2-tree-vn v1-provinces-vn v1-d-children v2-provinces-vn v2-provinces-en v2-w-path head-v1-tree
```

`bun run bench --list` lists cases. Omit URL to use `http://127.0.0.1:3000`; omit case names to measure all. Results include p50/p95/p99, RPS, received body bytes, 5xx or connection/read-body errors, and 429 counts. Each measurement stops sending new requests when `BENCH_DURATION_MS` (default 30 seconds) or `BENCH_MIN_REQUESTS` (default 10,000 sends) is reached; in-flight requests have a 15-second timeout. For quick measurement, lower both thresholds and set `BENCH_CONCURRENCY=1`, `BENCH_WARMUP_MS=0`. Keep rate limit/access log enabled during measurement for production comparison; do not compare debug numbers with release or with different DB configurations.

### Before going public

VPS Compose does not configure ingress. Keep HTTP on loopback or a private network with firewall. If opening to the Internet, use TLS and limit connections/timeouts at ingress you manage; the proxy must rewrite `X-Forwarded-For` if using client IP for quota.

Keep PostgreSQL on a private network. With multiple replicas, keep total `replicas × DATABASE_MAX_CONNECTIONS` under the DB connection budget after reserving connections for data import and administration. Keep application rate limits; add cluster-wide quota only after choosing where to apply it and verifying real IP.

Measure p95/p99, `429`/`503`/`504` rates, pool acquire, and PostgreSQL load with mixed code lookup, name search, and tree loading. Do not increase concurrency solely to reduce `503` if p99/acquire is rising. Warn when `logs/vietgeo-log-health.json` stops updating for over 20 seconds, `queue_full`, `io_errors`, or `lost` increases. `queue_full` means the producer had to wait, **not** log loss. Metrics are per sink and reset per PID. Keep finite shutdown budget at the supervisor; if a sink hangs or the process is killed, flush cannot be guaranteed. Disable access log at origin only after deciding ingress has sufficient alternative data.

See the [production readiness rehearsal report](docs/production-readiness.md) for measurements and unverified limits on real VPS.

## Tests

```sh
bun run fmt:check
bun run check
bun run lint
bun run test
```

Acceptance tests use a **new, separate** PostgreSQL database named `vietgeo_verify`, on an explicit loopback IP. Create a scratch directory **outside the repo**, configure `VIETGEO_TEST_DATABASE_URL` and `VIETGEO_TEST_SCRATCH`. Do not use the project database. Run:

```sh
cargo test --locked --test postgres_dataset -- --ignored --test-threads=1 --nocapture
```

## Project structure

- `src/modules/`: `router.rs` assembles directory API (`catalog/`), conversion (`conversion/`), status (`health/`), and documentation (`documentation/`).
- `src/server.rs`, `config/`, `database/`, `logging/`: process lifecycle, configuration, connection, and observability.
- `src/middleware/`, `response/`: shared HTTP policy and error responses.
- `src/bin/`, `scripts/`: operational commands, import/export, Postman sync, and benchmarking.
- `migrations/`: complete SQLx history, including structure and initial data. Do not change version prefixes or contents of applied SQL.
- `tests/postgres_dataset/`: acceptance scenarios, run via `tests/postgres_dataset.rs`.

See [where to edit code per feature](docs/architecture/api.md#where-to-edit-api).

## Data license

### V2 — Địa Chỉ Việt (CC BY 4.0)

Original source: [Vietnam Open Administrative Unit Data – Địa Chỉ Việt](https://diachiviet.com/du-lieu-mo/), [distribution](https://github.com/HuyChuong/vietnam-administrative-units), licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). VietGeo normalizes data, cross-checks names and citations with the [General Statistics Office directory](https://danhmuchanhchinh.nso.gov.vn/Default.aspx), then loads data into PostgreSQL. Citing the source does not imply the provider endorses VietGeo.

Legal normative texts and administrative documents are not subject to copyright protection (Article 15 of the Law on Intellectual Property).
