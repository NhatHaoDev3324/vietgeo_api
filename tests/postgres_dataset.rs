use bigdecimal::BigDecimal;
use serde_json::{Value, json};
use sqlx::{Connection, PgConnection};
use std::{
    collections::BTreeSet,
    env, fs,
    net::IpAddr,
    path::Path,
    process::{Command, Output},
    str::FromStr,
    time::Duration,
};
use tempfile::TempDir;
use tokio::time::timeout;
use url::{Host, Url};

#[path = "postgres_dataset/api.rs"]
mod api;

const MIGRATE: &str = env!("CARGO_BIN_EXE_migrate_database");
const CATALOG: &str = env!("CARGO_BIN_EXE_catalog_data");
const API: &str = env!("CARGO_BIN_EXE_vietgeo_api");
const MIGRATIONS: [&str; 5] = [
    "0001_create_dataset_registry.sql",
    "0002_create_administrative_units.sql",
    "0003_create_administrative_history.sql",
    "0004_retire_dataset_source_metadata.sql",
    "0005_split_administrative_catalogs.sql",
];
const MIGRATION_6: &str = "0006_retire_dataset_versioning.sql";
const MIGRATION_7: &str = "0007_clarify_catalog_table_names.sql";
const MIGRATION_8: &str = "0008_share_unit_types.sql";
const MIGRATION_9: &str = "0009_align_administrative_unit_columns.sql";
const MIGRATION_10: &str = "0010_add_administrative_unit_slugs.sql";
const V1_FILES: [&str; 3] = ["provinces.json", "districts.json", "wards.json"];
const V2_FILES: [&str; 2] = ["provinces.json", "wards.json"];
const WAIT: Duration = Duration::from_secs(20);

struct Harness {
    url: String,
    scratch: TempDir,
}

impl Harness {
    async fn open(repo: &Path) -> (Self, PgConnection) {
        let url = env::var("VIETGEO_TEST_DATABASE_URL").expect("set VIETGEO_TEST_DATABASE_URL");
        let parsed = Url::parse(&url).expect("invalid test database URL");
        let loopback = match parsed.host() {
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            Some(Host::Domain(host)) => host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback()),
            None => false,
        };
        assert!(
            loopback
                && matches!(parsed.scheme(), "postgres" | "postgresql")
                && parsed.path() == "/vietgeo_verify"
                && parsed.query_pairs().all(|(key, _)| key == "sslmode"),
            "use an explicit loopback IP and database vietgeo_verify; only sslmode may be set in the URL query"
        );
        let mut db = timeout(WAIT, PgConnection::connect(&url))
            .await
            .expect("test database connection timed out")
            .expect("could not connect to the temporary PostgreSQL database");
        let (database, server, fresh): (String, Option<String>, bool) = sqlx::query_as(
            "SELECT current_database()::text, host(inet_server_addr()),
                current_schema() = 'public' AND NOT EXISTS (
                    SELECT FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
                    WHERE n.nspname = 'public' OR c.relname = '_sqlx_migrations'
                )",
        )
        .fetch_one(&mut db)
        .await
        .unwrap();
        assert_eq!(database, "vietgeo_verify");
        assert!(server.is_some_and(|addr| addr.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())));
        assert!(fresh, "use a fresh database with an empty public schema");

        let scratch = env::var_os("VIETGEO_TEST_SCRATCH").expect("set VIETGEO_TEST_SCRATCH");
        let scratch = Path::new(&scratch)
            .canonicalize()
            .expect("test scratch must exist");
        assert!(
            !scratch.starts_with(repo.canonicalize().unwrap()),
            "scratch must be outside the repository"
        );
        let scratch = tempfile::Builder::new()
            .prefix("vietgeo-acceptance-")
            .tempdir_in(scratch)
            .unwrap();
        (Self { url, scratch }, db)
    }

    fn command(&self, executable: &str) -> Command {
        let mut command = Command::new(executable);
        command
            .current_dir(self.scratch.path())
            .env("DATABASE_URL", &self.url)
            .env("APP_HOST", "127.0.0.1")
            .env("APP_PORT", "0")
            .env("CATALOG_CACHE_TTL_SECONDS", "300")
            // Các kịch bản import kế tiếp phải nhìn thấy generation mới ngay.
            .env("CATALOG_REFRESH_INTERVAL_MS", "0");
        command
    }

    async fn migrate(&self, dir: &Path, code: i32) -> Output {
        let mut command = self.command(MIGRATE);
        command.arg(dir);
        run(command, code, "migrate_database").await
    }

    async fn catalog(&self, action: &str, dir: &Path, code: i32) -> Output {
        let mut command = self.command(CATALOG);
        command.arg(action).arg(dir);
        run(command, code, action).await
    }
}

async fn run(command: Command, code: i32, label: &str) -> Output {
    let mut command = tokio::process::Command::from(command);
    command.kill_on_drop(true);
    let output = timeout(WAIT, command.output())
        .await
        .unwrap_or_else(|_| panic!("{label}: child process timed out"))
        .unwrap_or_else(|error| panic!("{label}: could not run child process: {error}"));
    assert_eq!(
        output.status.code(),
        Some(code),
        "{label}: stderr: {}\nstdout: {}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout),
    );
    output
}

fn read_rows(path: &Path) -> Vec<Value> {
    serde_json::from_slice(
        &fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    )
    .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn code(row: &Value) -> &str {
    row["code"].as_str().unwrap()
}

fn source<const N: usize>(dir: &Path, files: [&str; N], counts: [usize; N]) -> [Vec<Value>; N] {
    std::array::from_fn(|i| {
        let mut rows = read_rows(&dir.join(files[i]));
        assert_eq!(rows.len(), counts[i], "{} row count", files[i]);
        rows.sort_unstable_by(|left, right| code(left).cmp(code(right)));
        assert!(rows.windows(2).all(|rows| code(&rows[0]) < code(&rows[1])));
        rows
    })
}

fn assert_rows(label: &str, actual: &[Value], expected: &[Value]) {
    assert_eq!(actual.len(), expected.len(), "{label}: row count");
    for (actual, expected) in actual.iter().zip(expected) {
        let keys = expected.as_object().unwrap();
        assert_eq!(
            actual.as_object().unwrap().len(),
            keys.len(),
            "{label}: keys in {actual}"
        );
        for (key, value) in keys {
            let actual = actual
                .get(key)
                .unwrap_or_else(|| panic!("{label}: unit {} missing {key}", code(expected)));
            if key == "area_km2" {
                let decimal =
                    |v: &Value| BigDecimal::from_str(v.as_number().unwrap().as_str()).unwrap();
                assert_eq!(
                    decimal(actual),
                    decimal(value),
                    "{label}: unit {} {key}",
                    code(expected)
                );
            } else {
                assert_eq!(actual, value, "{label}: unit {} {key}", code(expected));
            }
        }
    }
}

async fn execute(db: &mut PgConnection, sql: &str) {
    sqlx::raw_sql(sql).execute(db).await.unwrap();
}

type TrackingRow = (i64, bool, Vec<u8>, String);

async fn tracking(db: &mut PgConnection) -> Vec<TrackingRow> {
    sqlx::query_as("SELECT version, success, checksum, installed_on::text FROM _sqlx_migrations ORDER BY version")
        .fetch_all(db).await.unwrap()
}

fn assert_tracking(rows: &[TrackingRow], last: usize) {
    assert_eq!(rows.len(), last);
    for (i, (version, success, checksum, _)) in rows.iter().enumerate() {
        assert_eq!(*version, (i + 1) as i64);
        assert!(
            *success && checksum.len() == 48,
            "migration {version} not tracked"
        );
    }
}

async fn assert_catalog_schema(db: &mut PgConnection) {
    let retired: Vec<String> = sqlx::query_scalar(
        "SELECT relname::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = 'public' AND (c.relname LIKE 'dataset_%' OR c.relname LIKE '%dataset_version%')",
    )
    .fetch_all(&mut *db).await.unwrap();
    assert!(
        retired.is_empty(),
        "retired relations still present: {retired:?}"
    );
    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns
         WHERE table_schema = 'public' AND column_name LIKE '%dataset_version%'",
    )
    .fetch_all(&mut *db)
    .await
    .unwrap();
    assert!(
        columns.is_empty(),
        "version columns still present: {columns:?}"
    );
    let schemas: Vec<Value> = sqlx::query_scalar(
        "SELECT jsonb_object_agg(column_name, jsonb_build_array(
             data_type, is_nullable, identity_generation, generation_expression))
         FROM information_schema.columns
         WHERE table_schema = 'public' AND table_name IN ('administrative_units_v1', 'administrative_units_v2')
         GROUP BY table_name ORDER BY table_name",
    )
    .fetch_all(&mut *db)
    .await
    .unwrap();
    assert_eq!(schemas.len(), 2);
    assert_eq!(
        schemas[0], schemas[1],
        "both unit tables must have the same columns"
    );
    let schema = schemas[0].as_object().unwrap();
    assert_eq!(
        schema.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        BTreeSet::from([
            "code",
            "full_name",
            "id",
            "level",
            "name",
            "name_en",
            "parent_code",
            "parent_level",
            "slug",
            "type"
        ]),
    );

    let parent_keys: Vec<(String, Vec<String>, Vec<String>)> = sqlx::query_as(
        "SELECT t.relname::text,
                array_agg(child.attname::text ORDER BY k.ordinality),
                array_agg(parent.attname::text ORDER BY k.ordinality)
         FROM pg_constraint c JOIN pg_class t ON t.oid = c.conrelid
         JOIN pg_namespace n ON n.oid = t.relnamespace
         CROSS JOIN LATERAL unnest(c.conkey, c.confkey) WITH ORDINALITY
             AS k(child_num, parent_num, ordinality)
         JOIN pg_attribute child ON child.attrelid = t.oid AND child.attnum = k.child_num
         JOIN pg_attribute parent ON parent.attrelid = t.oid AND parent.attnum = k.parent_num
         WHERE n.nspname = 'public' AND t.relname IN ('administrative_units_v1', 'administrative_units_v2')
           AND c.contype = 'f' AND c.confrelid = c.conrelid AND c.convalidated
         GROUP BY t.relname, c.oid ORDER BY t.relname",
    )
    .fetch_all(&mut *db)
    .await
    .unwrap();
    assert_eq!(parent_keys.len(), 2);
    for ((table, child, parent), expected) in parent_keys
        .iter()
        .zip(["administrative_units_v1", "administrative_units_v2"])
    {
        assert_eq!(table, expected);
        assert_eq!(child, &["parent_level", "parent_code"]);
        assert_eq!(parent, &["level", "code"]);
    }

    let detail_columns: Vec<(String, Vec<String>)> = sqlx::query_as(
        "SELECT table_name::text, array_agg(column_name::text ORDER BY column_name)
         FROM information_schema.columns
         WHERE table_schema = 'public' AND table_name IN ('legal_documents_v2', 'province_details_v2')
         GROUP BY table_name ORDER BY table_name",
    )
    .fetch_all(db)
    .await
    .unwrap();
    assert_eq!(detail_columns.len(), 2);
    for ((table, columns), (expected_table, expected_columns)) in detail_columns.iter().zip([
        ("legal_documents_v2", &["id", "source_citation"][..]),
        (
            "province_details_v2",
            &["level", "reported_child_count", "unit_id"],
        ),
    ]) {
        assert_eq!(table, expected_table);
        assert_eq!(columns.as_slice(), expected_columns);
    }
}

async fn check_fresh(h: &Harness, db: &mut PgConnection, migrations: &Path, v1_dir: &Path) {
    let partial = h.scratch.path().join("partial");
    fs::create_dir_all(partial.join("v1")).unwrap();
    for file in V1_FILES {
        fs::copy(v1_dir.join(file), partial.join("v1").join(file)).unwrap();
    }
    h.migrate(migrations, 0).await;
    assert_tracking(&tracking(db).await, 14);
    assert_catalog_schema(db).await;
    let mut server = api::Server::start(h).await;
    let mut sql_server = api::Server::start_with_config(h, 0, 0).await;
    server.check_empty().await;
    sql_server.check_empty().await;
    let failed = h.catalog("import-all", &partial, 1).await;
    assert!(String::from_utf8_lossy(&failed.stderr).contains("v2"));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM administrative_units_v1")
        .fetch_one(&mut *db)
        .await
        .unwrap();
    assert_eq!(count, 63 + 696 + 10035);
    server.check_not_ready().await;
    sql_server.check_not_ready().await;
    server.stop().await;
    sql_server.stop().await;

    execute(
        db,
        "DROP TABLE public.administrative_conversion_edges, public.administrative_conversion_units,
                 public.administrative_conversion_sources, public.ward_details_v2, public.province_details_v2,
                 public.legal_documents_v2, public.administrative_units_v2, public.unit_types,
                 public.administrative_units_v1, public._sqlx_migrations;
         DROP FUNCTION public.administrative_unit_slug(text);
         DROP FUNCTION public.administrative_unit_name_en(text, text)",
    )
    .await;
}

async fn seed_legacy(db: &mut PgConnection) {
    execute(db, r#"
        INSERT INTO dataset_versions (version_key, format_version, built_on, law_coverage_through, content_sha256)
        VALUES ('active-fixture', '5', '2026-01-01', '2025-12-31', decode(repeat('ab', 32), 'hex')),
               ('inactive-fixture', '5', '2026-01-01', '2025-12-31', decode(repeat('cd', 32), 'hex'));
        UPDATE dataset_state SET active_dataset_version_id = (SELECT id FROM dataset_versions WHERE version_key = 'active-fixture');
        INSERT INTO dataset_files (dataset_version_id, relative_path, byte_count, row_count, sha256)
        SELECT id, 'wards.json', 100, CASE version_key WHEN 'active-fixture' THEN 3 ELSE 2 END,
               content_sha256 FROM dataset_versions;
        INSERT INTO dataset_import_runs (requested_version_key, dataset_version_id, status, finished_at,
                                         added_count, changed_count, absent_count, unchanged_count)
        SELECT version_key, id, 'succeeded', now(),
               CASE version_key WHEN 'active-fixture' THEN 5 ELSE 3 END, 0, 0, 0
        FROM dataset_versions;

        INSERT INTO administrative_units (dataset_version_id, level, code, name, full_name, type_key, source_url)
        SELECT id, 1, '01', CASE version_key WHEN 'active-fixture' THEN 'Mẫu' ELSE 'Cũ' END,
               CASE version_key WHEN 'active-fixture' THEN 'Thành phố Mẫu' ELSE 'Thành phố Cũ' END,
               'central_city', 'https://example.com/legacy-source'
        FROM dataset_versions;
        INSERT INTO administrative_units (dataset_version_id, level, code, name, full_name, type_key)
        SELECT id, 1, '00', 'Số Không', 'Tỉnh Số Không', 'province'
        FROM dataset_versions WHERE version_key = 'active-fixture';
        INSERT INTO administrative_units (dataset_version_id, level, code, name, type_key, parent_id)
        SELECT v.id, 2, w.code, w.name, w.type_key, p.id
        FROM (VALUES ('active-fixture', '00000', 'Xã Số Không', 'commune', '00'),
                     ('active-fixture', '00008', 'Phường Mẫu', 'ward', '01'),
                     ('active-fixture', '20333', 'Đặc khu Mẫu', 'special_zone', '01'),
                     ('inactive-fixture', '00008', 'Phường Cũ', 'ward', '01'),
                     ('inactive-fixture', '99999', 'Xã Cũ', 'commune', '01'))
            AS w(version_key, code, name, type_key, parent_code)
        JOIN dataset_versions v USING (version_key)
        JOIN administrative_units p ON p.dataset_version_id = v.id AND p.level = 1 AND p.code = w.parent_code;
        INSERT INTO province_profiles (unit_id, dataset_version_id, reported_ward_count)
        SELECT id, dataset_version_id, CASE code WHEN '00' THEN 1 ELSE 2 END
        FROM administrative_units WHERE level = 1;
        INSERT INTO legal_documents (citation) VALUES ('active only'), ('inactive only'), ('shared');
        INSERT INTO ward_profiles (unit_id, dataset_version_id, postal_code, area_km2, reported_population, legal_document_id)
        SELECT u.id, u.dataset_version_id, w.postal_code, w.area_km2, w.population, d.id
        FROM (VALUES ('active-fixture', '00000', '00000', 1.25, 0, 'active only'),
                     ('active-fixture', '00008', '01234', 1.2345678901234567890123456789, 12345, 'shared'),
                     ('active-fixture', '20333', '01235', 2.5, NULL, 'active only'),
                     ('inactive-fixture', '00008', '98765', 9.9, 23456, 'shared'),
                     ('inactive-fixture', '99999', '98766', 9.8, 23457, 'inactive only'))
            AS w(version_key, code, postal_code, area_km2, population, citation)
        JOIN dataset_versions v USING (version_key)
        JOIN administrative_units u ON u.dataset_version_id = v.id AND u.level = 2 AND u.code = w.code
        JOIN legal_documents d USING (citation);
        INSERT INTO pre_merge_units (level, code, name, full_name, type_key, parent_code) VALUES
             (1, '00', 'Di sản', 'Tỉnh Di sản', 'province', NULL),
             (2, '000', 'Di sản', 'Huyện Di sản', 'district', '00'),
             (3, '00000', 'Di sản', 'Xã Di sản', 'commune', '000');
    "#).await;
}

async fn legacy_image(db: &mut PgConnection) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
           'state', (SELECT to_jsonb(s) FROM dataset_state s),
           'versions', (SELECT jsonb_agg(to_jsonb(v) ORDER BY id) FROM dataset_versions v),
           'files', (SELECT jsonb_agg(to_jsonb(f) ORDER BY dataset_version_id, relative_path) FROM dataset_files f),
           'runs', (SELECT jsonb_agg(to_jsonb(r) ORDER BY id) FROM dataset_import_runs r),
           'units', (SELECT jsonb_agg(to_jsonb(u) ORDER BY id) FROM administrative_units u),
           'province_profiles', (SELECT jsonb_agg(to_jsonb(p) ORDER BY unit_id) FROM province_profiles p),
           'ward_profiles', (SELECT jsonb_agg(to_jsonb(w) ORDER BY unit_id) FROM ward_profiles w),
           'documents', (SELECT jsonb_agg(to_jsonb(d) ORDER BY id) FROM legal_documents d),
           'pre_merge', (SELECT jsonb_agg(to_jsonb(u) ORDER BY level, code) FROM pre_merge_units u))",
    )
    .fetch_one(db).await.unwrap()
}

async fn check_upgrade(h: &Harness, db: &mut PgConnection, migrations: &Path) {
    let old = h.scratch.path().join("legacy-migrations");
    fs::create_dir(&old).unwrap();
    for file in MIGRATIONS {
        fs::copy(migrations.join(file), old.join(file)).unwrap();
    }
    h.migrate(&old, 0).await;
    let first = tracking(db).await;
    assert_tracking(&first, 5);
    seed_legacy(db).await;

    for (label, damage, repair) in [
        (
            "missing active registration",
            "UPDATE dataset_state SET active_dataset_version_id = NULL",
            "UPDATE dataset_state SET active_dataset_version_id = (SELECT id FROM dataset_versions WHERE version_key = 'active-fixture')",
        ),
        (
            "invalid legacy ward prefix",
            "UPDATE administrative_units SET name = 'Phường Xã Mẫu' WHERE level = 2 AND type_key = 'ward' AND dataset_version_id = (SELECT active_dataset_version_id FROM dataset_state)",
            "UPDATE administrative_units SET name = 'Phường Mẫu' WHERE level = 2 AND type_key = 'ward' AND dataset_version_id = (SELECT active_dataset_version_id FROM dataset_state)",
        ),
        (
            "inconsistent active profile",
            "UPDATE province_profiles SET reported_ward_count = 0 WHERE unit_id = (SELECT id FROM administrative_units WHERE level = 1 AND code = '00')",
            "UPDATE province_profiles SET reported_ward_count = 1 WHERE unit_id = (SELECT id FROM administrative_units WHERE level = 1 AND code = '00')",
        ),
        (
            "late migration write failure",
            "ALTER TABLE administrative_units ADD CONSTRAINT acceptance_block_backfill CHECK (level <> 2 OR full_name IS NULL)",
            "ALTER TABLE administrative_units DROP CONSTRAINT acceptance_block_backfill",
        ),
    ] {
        execute(db, damage).await;
        let before = legacy_image(db).await;
        let failed = h.migrate(migrations, 1).await;
        let diagnostic = String::from_utf8_lossy(&failed.stderr);
        assert!(
            diagnostic.contains("migration 6: PostgreSQL SQLSTATE 23514"),
            "{label}: {diagnostic}"
        );
        assert_eq!(
            tracking(db).await,
            first,
            "{label}: migration tracking changed"
        );
        assert_eq!(
            legacy_image(db).await,
            before,
            "{label}: migration left partial writes"
        );
        execute(db, repair).await;
    }

    fs::copy(migrations.join(MIGRATION_6), old.join(MIGRATION_6)).unwrap();
    h.migrate(&old, 0).await;
    let before_rename = tracking(db).await;
    assert_tracking(&before_rename, 6);
    assert_eq!(&before_rename[..5], first.as_slice());
    let old_units: i64 =
        sqlx::query_scalar("SELECT 'public.administrative_units'::regclass::oid::bigint")
            .fetch_one(&mut *db)
            .await
            .unwrap();

    fs::copy(migrations.join(MIGRATION_7), old.join(MIGRATION_7)).unwrap();
    h.migrate(&old, 0).await;
    let new_units: (i64, bool) = sqlx::query_as(
        "SELECT 'public.administrative_units_v2'::regclass::oid::bigint,
                to_regclass('public.administrative_units') IS NULL",
    )
    .fetch_one(&mut *db)
    .await
    .unwrap();
    assert_eq!(
        new_units,
        (old_units, true),
        "v2 table must be renamed in place"
    );
    let before_share = tracking(db).await;
    assert_tracking(&before_share, 7);
    assert_eq!(&before_share[..6], before_rename.as_slice());

    fs::copy(migrations.join(MIGRATION_8), old.join(MIGRATION_8)).unwrap();
    h.migrate(&old, 0).await;
    let before_align = tracking(db).await;
    assert_tracking(&before_align, 8);
    assert_eq!(&before_align[..7], before_share.as_slice());

    for file in [MIGRATION_9, MIGRATION_10] {
        fs::copy(migrations.join(file), old.join(file)).unwrap();
    }
    h.migrate(&old, 0).await;
    let before_sync = tracking(db).await;
    assert_tracking(&before_sync, 10);
    assert_eq!(&before_sync[..8], before_align.as_slice());
    let retained_columns = "SELECT jsonb_build_array(
         (SELECT jsonb_agg(to_jsonb(u) - ARRAY['type_key', 'type', 'parent_id', 'parent_code', 'name_en'] ORDER BY id)
          FROM administrative_units_v1 u),
         (SELECT jsonb_agg(to_jsonb(u) - ARRAY['type_key', 'type', 'parent_id', 'parent_code', 'name_en'] ORDER BY id)
          FROM administrative_units_v2 u),
         (SELECT jsonb_agg(to_jsonb(p) - ARRAY['reported_ward_count', 'reported_child_count'] ORDER BY unit_id)
          FROM province_details_v2 p),
         (SELECT jsonb_agg(w ORDER BY unit_id) FROM ward_details_v2 w),
         (SELECT jsonb_agg(id ORDER BY id) FROM legal_documents_v2))";
    let before_image = database_image(db, retained_columns).await;

    h.migrate(migrations, 0).await;
    let upgraded = tracking(db).await;
    assert_tracking(&upgraded, 14);
    assert_eq!(
        &upgraded[..10],
        before_sync.as_slice(),
        "pre-0011 tracking changed"
    );
    assert_eq!(
        database_image(db, retained_columns).await,
        before_image,
        "0011–0014 changed retained columns or normalized IDs"
    );
    h.migrate(migrations, 0).await;
    assert_eq!(tracking(db).await, upgraded);
    assert_catalog_schema(db).await;

    let provinces = [
        json!({"level":1, "code":"00", "name":"Số Không", "full_name":"Tỉnh Số Không", "type":"province",
               "parent_code":null, "slug":"so-khong", "reported_child_count":1}),
        json!({"level":1, "code":"01", "name":"Mẫu", "full_name":"Thành phố Mẫu", "type":"central_city",
               "parent_code":null, "slug":"mau", "reported_child_count":2}),
    ];
    let wards: Vec<Value> = serde_json::from_str(r#"[
        {"level":2, "code":"00000", "name":"Số Không", "full_name":"Xã Số Không", "type":"commune", "parent_code":"00",
         "slug":"so-khong", "postal_code":"00000", "area_km2":1.25, "reported_population":0, "source_citation":"active only"},
        {"level":2, "code":"00008", "name":"Mẫu", "full_name":"Phường Mẫu", "type":"ward", "parent_code":"01",
         "slug":"mau", "postal_code":"01234", "area_km2":1.2345678901234567890123456789, "reported_population":12345, "source_citation":"shared"},
        {"level":2, "code":"20333", "name":"Mẫu", "full_name":"Đặc khu Mẫu", "type":"special_zone", "parent_code":"01",
         "slug":"mau", "postal_code":"01235", "area_km2":2.5, "reported_population":null, "source_citation":"active only"}
    ]"#).unwrap();
    assert_rows(
        "upgraded provinces",
        &database_rows(db, V2_PROVINCES).await,
        &provinces,
    );
    assert_rows("upgraded wards", &database_rows(db, V2_WARDS).await, &wards);
    let docs: Vec<String> = sqlx::query_scalar(
        "SELECT source_citation FROM legal_documents_v2 ORDER BY source_citation",
    )
    .fetch_all(&mut *db)
    .await
    .unwrap();
    assert_eq!(docs, ["active only", "shared"]);
    for (level, code, parent, full_name, kind) in [
        (1, "00", None, "Tỉnh Di sản", "province"),
        (2, "000", Some("00"), "Huyện Di sản", "district"),
        (3, "00000", Some("000"), "Xã Di sản", "commune"),
    ] {
        assert_rows(
            "upgraded v1 units",
            &historical_rows(db, level).await,
            &[
                json!({"level":level, "code":code, "name":"Di sản", "full_name":full_name,
                     "type":kind, "parent_code":parent, "slug":"di-san"}),
            ],
        );
    }
}

async fn historical_rows(db: &mut PgConnection, level: i16) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT json_build_object('level', u.level, 'code', u.code, 'name', u.name, 'full_name', u.full_name,
                'type', u.type, 'parent_code', u.parent_code, 'slug', u.slug)
         FROM administrative_units_v1 u
         WHERE u.level = $1 ORDER BY u.code",
    )
    .bind(level)
    .fetch_all(db)
    .await
    .unwrap()
}

const V2_PROVINCES: &str =
    "SELECT json_build_object('level', u.level, 'code', u.code, 'name', u.name, 'full_name', u.full_name,
            'type', u.type, 'parent_code', u.parent_code, 'slug', u.slug, 'reported_child_count', p.reported_child_count)
     FROM administrative_units_v2 u LEFT JOIN province_details_v2 p ON p.unit_id = u.id
     WHERE u.level = 1 ORDER BY u.code";
const V2_WARDS: &str =
    "SELECT json_build_object('level', u.level, 'code', u.code, 'name', u.name, 'full_name', u.full_name,
            'type', u.type, 'parent_code', u.parent_code, 'slug', u.slug, 'postal_code', w.postal_code,
            'area_km2', w.area_km2, 'reported_population', w.reported_population, 'source_citation', d.source_citation)
     FROM administrative_units_v2 u
     LEFT JOIN ward_details_v2 w ON w.unit_id = u.id LEFT JOIN legal_documents_v2 d ON d.id = w.legal_document_id
     WHERE u.level = 2 ORDER BY u.code";

async fn database_rows(db: &mut PgConnection, statement: &str) -> Vec<Value> {
    sqlx::query_scalar(statement).fetch_all(db).await.unwrap()
}

async fn database_image(db: &mut PgConnection, statement: &str) -> Value {
    sqlx::query_scalar(statement).fetch_one(db).await.unwrap()
}

async fn assert_database(db: &mut PgConnection, v1: &[Vec<Value>; 3], v2: &[Vec<Value>; 2]) {
    for (i, (file, rows)) in V1_FILES.into_iter().zip(v1).enumerate() {
        assert_rows(file, &historical_rows(db, i as i16 + 1).await, rows);
    }
    for ((file, rows), statement) in V2_FILES.into_iter().zip(v2).zip([V2_PROVINCES, V2_WARDS]) {
        assert_rows(file, &database_rows(db, statement).await, rows);
    }
    let orphan_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM legal_documents_v2 d WHERE NOT EXISTS (
             SELECT FROM ward_details_v2 w WHERE w.legal_document_id = d.id
         )",
    )
    .fetch_one(db)
    .await
    .unwrap();
    assert_eq!(orphan_count, 0);
}

async fn check_constraints(db: &mut PgConnection) {
    for (label, statement, state) in [
        (
            "v2 name not null",
            "UPDATE administrative_units_v2 SET name = NULL WHERE level = 2",
            "23502",
        ),
        (
            "v2 full name not null",
            "UPDATE administrative_units_v2 SET full_name = NULL WHERE level = 2",
            "23502",
        ),
        (
            "v2 base name prefix",
            "UPDATE administrative_units_v2 SET name = 'Phường Phường Mẫu', full_name = 'Phường Phường Phường Mẫu' WHERE code = '00008'",
            "23514",
        ),
        (
            "v2 full name mismatch",
            "UPDATE administrative_units_v2 SET full_name = 'Xã Mẫu' WHERE code = '00008'",
            "23514",
        ),
        (
            "v2 code format",
            "UPDATE administrative_units_v2 SET code = '08' WHERE code = '00008'",
            "23514",
        ),
        (
            "v2 ward parent required",
            "UPDATE administrative_units_v2 SET parent_code = NULL WHERE code = '00008'",
            "23514",
        ),
        (
            "v2 orphan parent",
            "UPDATE administrative_units_v2 SET parent_code = '99' WHERE code = '00008'",
            "23503",
        ),
        (
            "v2 unique level and code",
            "UPDATE administrative_units_v2 SET code = '20333' WHERE code = '00008'",
            "23505",
        ),
        (
            "v2 identity primary key",
            "INSERT INTO administrative_units_v2 (id, level, code, name, full_name, type)
            OVERRIDING SYSTEM VALUE SELECT id, 1, '02', 'Kiểm tra', 'Tỉnh Kiểm tra', 'province'
            FROM administrative_units_v2 WHERE level = 1 AND code = '01'",
            "23505",
        ),
        (
            "v2 ward profile level FK",
            "UPDATE ward_details_v2 SET unit_id = (SELECT id FROM administrative_units_v2 WHERE level = 1 AND code = '00') WHERE unit_id = (SELECT id FROM administrative_units_v2 WHERE code = '00008')",
            "23503",
        ),
        (
            "v2 ward document FK",
            "UPDATE ward_details_v2 SET legal_document_id = -1",
            "23503",
        ),
        (
            "v2 area must be positive",
            "UPDATE ward_details_v2 SET area_km2 = 0",
            "23514",
        ),
        (
            "v1 unique level and code",
            "INSERT INTO administrative_units_v1 (level, code, name, full_name, type, parent_code)
             VALUES (3, '00000', 'Lặp', 'Xã Lặp', 'commune', '000')",
            "23505",
        ),
        (
            "v1 orphan parent",
            "UPDATE administrative_units_v1 SET parent_code = '999' WHERE code = '00000'",
            "23503",
        ),
        (
            "v1 rejects v2-only type",
            "UPDATE administrative_units_v1 SET type = 'special_zone' WHERE code = '00000'",
            "23503",
        ),
        (
            "v1 district type cannot be used for a ward",
            "UPDATE administrative_units_v1 SET type = 'district' WHERE code = '00000'",
            "23503",
        ),
        (
            "v2 rejects v1-only type",
            "UPDATE administrative_units_v2 SET type = 'district' WHERE code = '00'",
            "23503",
        ),
        (
            "v1 references its level in the shared dictionary",
            "UPDATE unit_types SET level_v1 = 2 WHERE key = 'commune'",
            "23503",
        ),
        (
            "v2 references its level in the shared dictionary",
            "UPDATE unit_types SET level_v2 = 1 WHERE key = 'commune'",
            "23503",
        ),
    ] {
        let mut tx = db.begin().await.unwrap();
        let result = sqlx::query(statement).execute(&mut *tx).await;
        tx.rollback().await.unwrap();
        let error = result.expect_err(label);
        assert_eq!(
            error.as_database_error().and_then(|e| e.code()).as_deref(),
            Some(state),
            "{label}: {error}"
        );
    }

    for (table, child, wrong_level_parent) in [
        ("administrative_units_v1", "00000", "00"),
        ("administrative_units_v2", "00008", "20333"),
    ] {
        let mut tx = db.begin().await.unwrap();
        let result = sqlx::query(&format!(
            "UPDATE {table} SET parent_code = $1 WHERE code = $2"
        ))
        .bind(wrong_level_parent)
        .bind(child)
        .execute(&mut *tx)
        .await;
        tx.rollback().await.unwrap();
        let error =
            result.expect_err("must reject a parent code that only exists at another level");
        assert!(
            matches!(
                error.as_database_error().and_then(|e| e.code()).as_deref(),
                Some("23503" | "23514")
            ),
            "{table}: wrong-level parent: {error}"
        );
    }

    let indexes: Vec<(String, Vec<String>)> = sqlx::query_as(
        "SELECT t.relname::text, array_agg(a.attname::text ORDER BY k.ordinality)
         FROM pg_index i JOIN pg_class t ON t.oid = i.indrelid
         JOIN pg_namespace n ON n.oid = t.relnamespace
         CROSS JOIN LATERAL unnest(i.indkey) WITH ORDINALITY AS k(attnum, ordinality)
         JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = k.attnum
         WHERE n.nspname = 'public' AND i.indisvalid AND k.ordinality <= i.indnkeyatts
         GROUP BY t.relname, i.indexrelid",
    )
    .fetch_all(db)
    .await
    .unwrap();
    for (table, columns) in [
        ("administrative_units_v2", &["level", "code"][..]),
        ("administrative_units_v1", &["level", "code"]),
        ("ward_details_v2", &["legal_document_id"]),
    ] {
        assert!(
            indexes.iter().any(|(t, keys)| {
                t == table && keys.iter().map(String::as_str).eq(columns.iter().copied())
            }),
            "missing index on {table} {columns:?}"
        );
    }
    for table in ["administrative_units_v1", "administrative_units_v2"] {
        assert!(
            indexes.iter().any(|(t, keys)| {
                t == table
                    && match keys.as_slice() {
                        [parent, code] => parent == "parent_code" && code == "code",
                        [level, parent, code] => {
                            level == "parent_level" && parent == "parent_code" && code == "code"
                        }
                        _ => false,
                    }
            }),
            "missing child lookup index on {table}"
        );
    }
}

fn write_fixture(dir: &Path, file: &str, row: &Value) {
    fs::write(
        dir.join(file),
        serde_json::to_vec(std::slice::from_ref(row)).unwrap(),
    )
    .unwrap();
}

async fn check_failed_import(
    h: &Harness,
    db: &mut PgConnection,
    v1: &[Vec<Value>; 3],
    v2: &[Vec<Value>; 2],
) {
    let root = h.scratch.path().join("corrupt");
    let v1_dir = root.join("v1");
    let v2_dir = root.join("v2");

    let ward_v1 = &v1[2][0];
    let district = v1[1]
        .iter()
        .find(|row| row["code"] == ward_v1["parent_code"])
        .unwrap();
    let province_v1 = v1[0]
        .iter()
        .find(|row| row["code"] == district["parent_code"])
        .unwrap();
    let mut ward_v2 = v2[1][0].clone();
    let mut province_v2 = v2[0]
        .iter()
        .find(|row| row["code"] == ward_v2["parent_code"])
        .unwrap()
        .clone();
    province_v2["reported_child_count"] = json!(1);
    for (dir, files, rows) in [
        (
            &v1_dir,
            V1_FILES.as_slice(),
            &[province_v1, district, ward_v1][..],
        ),
        (&v2_dir, V2_FILES.as_slice(), &[&province_v2, &ward_v2][..]),
    ] {
        fs::create_dir_all(dir).unwrap();
        for (file, row) in files.iter().zip(rows) {
            write_fixture(dir, file, row);
        }
    }

    // Each import replaces its catalog, but v1 may commit before a v2 failure.
    let v1_image = "SELECT jsonb_agg(u ORDER BY id) FROM administrative_units_v1 u";
    let v2_image = "SELECT jsonb_build_array(
         (SELECT jsonb_agg(u ORDER BY id) FROM administrative_units_v2 u),
         (SELECT jsonb_agg(p ORDER BY unit_id) FROM province_details_v2 p),
         (SELECT jsonb_agg(w ORDER BY unit_id) FROM ward_details_v2 w),
         (SELECT jsonb_agg(d ORDER BY id) FROM legal_documents_v2 d))";
    let before_v1 = database_image(db, v1_image).await;
    let before_v2 = database_image(db, v2_image).await;

    for (dir, file, original, field, value) in [
        (
            &v1_dir,
            V1_FILES[0],
            province_v1,
            "parent_code",
            Some(json!("01")),
        ),
        (&v1_dir, V1_FILES[0], province_v1, "parent_code", None),
        (
            &v1_dir,
            V1_FILES[2],
            ward_v1,
            "parent_code",
            Some(json!("999")),
        ),
        (
            &v1_dir,
            V1_FILES[2],
            ward_v1,
            "slug",
            Some(json!("stale-slug")),
        ),
        (&v1_dir, V1_FILES[2], ward_v1, "slug", None),
        (&v2_dir, V2_FILES[0], &province_v2, "parent_code", None),
        (
            &v2_dir,
            V2_FILES[0],
            &province_v2,
            "slug",
            Some(json!("stale-slug")),
        ),
        (
            &v2_dir,
            V2_FILES[1],
            &ward_v2,
            "parent_code",
            Some(json!("99")),
        ),
        (
            &v2_dir,
            V2_FILES[1],
            &ward_v2,
            "slug",
            Some(json!("stale-slug")),
        ),
        (&v2_dir, V2_FILES[1], &ward_v2, "slug", None),
        (&v2_dir, V2_FILES[1], &ward_v2, "reported_population", None),
    ] {
        let mut invalid = original.clone();
        let missing = value.is_none();
        if let Some(value) = value {
            invalid[field] = value;
        } else {
            invalid.as_object_mut().unwrap().remove(field).unwrap();
        }
        write_fixture(dir, file, &invalid);
        let failed = h.catalog("import-all", &root, 1).await;
        let diagnostic = String::from_utf8_lossy(&failed.stderr);
        assert!(diagnostic.contains(file), "{}: {diagnostic}", dir.display());
        if field == "slug" || missing {
            assert!(diagnostic.contains(field), "{file}: {diagnostic}");
        }
        if field == "slug" && !missing {
            assert!(diagnostic.contains(code(original)), "{file}: {diagnostic}");
        }
        if dir == &v1_dir {
            assert_eq!(
                database_image(db, v1_image).await,
                before_v1,
                "{file}: failed import changed v1"
            );
        }
        assert_eq!(
            database_image(db, v2_image).await,
            before_v2,
            "{file}: failed import changed v2"
        );
        write_fixture(dir, file, original);
    }

    ward_v2["postal_code"] = json!("00000");
    ward_v2["source_citation"] = json!("acceptance failed import only");
    write_fixture(&v2_dir, V2_FILES[1], &ward_v2);
    execute(db, "ALTER TABLE ward_details_v2 ADD CONSTRAINT acceptance_import_postal_check CHECK (postal_code <> '00000') NOT VALID").await;
    let failed = h.catalog("import-all", &root, 1).await;
    let diagnostic = String::from_utf8_lossy(&failed.stderr);
    assert!(
        diagnostic.contains("acceptance_import_postal_check"),
        "{diagnostic}"
    );
    assert_eq!(database_image(db, v2_image).await, before_v2);
    execute(
        db,
        "ALTER TABLE ward_details_v2 DROP CONSTRAINT acceptance_import_postal_check",
    )
    .await;
}

async fn check_export(h: &Harness, v1: &[Vec<Value>; 3], v2: &[Vec<Value>; 2]) {
    let export = h.scratch.path().join("export");
    h.catalog("export", &export, 0).await;
    let files = [
        export.join("v1").join("provinces.json"),
        export.join("v1").join("districts.json"),
        export.join("v1").join("wards.json"),
        export.join("v2").join("provinces.json"),
        export.join("v2").join("wards.json"),
    ];
    let before = files.each_ref().map(|file| fs::read(file).unwrap());
    h.catalog("export", &export, 1).await;
    assert_eq!(files.each_ref().map(|file| fs::read(file).unwrap()), before);
    for (version, files, rows) in [
        ("v1", V1_FILES.as_slice(), v1.as_slice()),
        ("v2", V2_FILES.as_slice(), v2.as_slice()),
    ] {
        let dir = export.join(version);
        for (file, expected) in files.iter().zip(rows) {
            assert_rows(file, &read_rows(&dir.join(file)), expected);
        }
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort_unstable();
        let mut expected = files.to_vec();
        expected.sort_unstable();
        assert_eq!(names, expected, "{version}: unexpected export files");
    }
}

async fn check_slug_updates(db: &mut PgConnection) {
    let mut tx = db.begin().await.unwrap();
    for table in ["administrative_units_v1", "administrative_units_v2"] {
        let updated: Vec<(String, String)> = sqlx::query_as(&format!(
            "UPDATE {table} SET name = $1 WHERE level = 1 AND code IN ('01', '04') RETURNING name_en, slug"
        ))
        .bind(" -- Đa\u{306}\u{323}k!\t  LẮK.& -- ")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
        let expected = (" -- Dak!\t  LAK.& -- ".to_owned(), "dak-lak".to_owned());
        assert_eq!(updated, [expected.clone(), expected], "{table}");
    }
    tx.rollback().await.unwrap();
}

#[tokio::test]
#[ignore = "requires a fresh loopback PostgreSQL database named vietgeo_verify"]
async fn postgres_dataset_end_to_end() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let migrations = repo.join("migrations");
    let data = repo.join("data");
    let v1 = source(&data.join("v1"), V1_FILES, [63, 696, 10035]);
    let v2 = source(&data.join("v2"), V2_FILES, [34, 3321]);

    let (h, mut db) = Harness::open(repo).await;
    check_fresh(&h, &mut db, &migrations, &data.join("v1")).await;
    check_upgrade(&h, &mut db, &migrations).await;
    check_constraints(&mut db).await;

    let mut server = api::Server::start_with_config(&h, 300, 50).await;
    server.check_migrated_fixture().await;
    check_failed_import(&h, &mut db, &v1, &v2).await;
    h.catalog("import-all", &data, 0).await;
    assert_database(&mut db, &v1, &v2).await;
    server.wait_for_import().await;
    server.check_catalogs(&v1, &v2).await;
    let mut sql_server = api::Server::start_with_config(&h, 0, 0).await;
    server.check_snapshot_parity(&mut sql_server).await;
    server.stop().await;
    sql_server.stop().await;
    check_slug_updates(&mut db).await;
    check_export(&h, &v1, &v2).await;
}
