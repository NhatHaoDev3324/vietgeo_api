use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use serde_json::Value;
use sqlx::{Connection, PgConnection};

use super::{
    api::Server,
    harness::{self, Harness, assert_rows},
};

pub(super) const MIGRATIONS: [&str; 5] = [
    "0001_create_dataset_registry.sql",
    "0002_create_administrative_units.sql",
    "0003_create_administrative_history.sql",
    "0004_retire_dataset_source_metadata.sql",
    "0005_split_administrative_catalogs.sql",
];
pub(super) const MIGRATION_6: &str = "0006_retire_dataset_versioning.sql";
pub(super) const MIGRATION_7: &str = "0007_clarify_catalog_table_names.sql";
pub(super) const MIGRATION_8: &str = "0008_share_unit_types.sql";
pub(super) const MIGRATION_9: &str = "0009_align_administrative_unit_columns.sql";
pub(super) const MIGRATION_10: &str = "0010_add_administrative_unit_slugs.sql";
const SEED_MIGRATIONS: [&str; 2] = [
    "0015_seed_administrative_catalog_v1.sql",
    "0016_seed_administrative_catalog_v2.sql",
];
const INDEX_MIGRATIONS: [&str; 1] = ["0017_add_catalog_slug_indexes.sql"];
const PRE_SEED_VERSION: usize = 14;
pub(super) const V1_FILES: [&str; 3] = ["provinces.json", "districts.json", "wards.json"];
pub(super) const V2_FILES: [&str; 2] = ["provinces.json", "wards.json"];

pub(super) async fn execute(db: &mut PgConnection, sql: &str) {
    sqlx::raw_sql(sql).execute(db).await.unwrap();
}

type TrackingRow = (i64, bool, Vec<u8>, String);

pub(super) async fn tracking(db: &mut PgConnection) -> Vec<TrackingRow> {
    sqlx::query_as("SELECT version, success, checksum, installed_on::text FROM _sqlx_migrations ORDER BY version")
        .fetch_all(db).await.unwrap()
}

pub(super) fn assert_tracking(rows: &[TrackingRow], last: usize) {
    assert_eq!(rows.len(), last);
    for (i, (version, success, checksum, _)) in rows.iter().enumerate() {
        assert_eq!(*version, (i + 1) as i64);
        assert!(
            *success && checksum.len() == 48,
            "migration {version} not tracked"
        );
    }
}

pub(super) fn stage_pre_seed(migrations: &Path, scratch: &Path) -> PathBuf {
    let staged = scratch.join("pre-seed-migrations");
    std::fs::create_dir(&staged).unwrap();
    for entry in std::fs::read_dir(migrations).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        let version = name
            .to_str()
            .and_then(|name| name.strip_suffix(".sql"))
            .and_then(|name| name.split_once('_'))
            .and_then(|(version, _)| version.parse::<usize>().ok());
        if version.is_some_and(|version| version <= PRE_SEED_VERSION) {
            std::fs::copy(entry.path(), staged.join(name)).unwrap();
        }
    }
    staged
}

fn assert_seed_tracking(rows: &[TrackingRow], pre_seed: &[TrackingRow]) {
    assert_tracking(
        rows,
        pre_seed.len() + SEED_MIGRATIONS.len() + INDEX_MIGRATIONS.len(),
    );
    assert_eq!(&rows[..pre_seed.len()], pre_seed);
}

pub(super) async fn assert_catalog_schema(db: &mut PgConnection) {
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
    .fetch_all(&mut *db)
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

pub(super) async fn assert_slug_indexes(db: &mut PgConnection) {
    let indexes: Vec<String> = sqlx::query_scalar(
        "SELECT indexname::text FROM pg_indexes
         WHERE schemaname = 'public'
           AND indexname IN ('administrative_units_v1_slug_idx', 'administrative_units_v2_slug_en_idx')
         ORDER BY indexname",
    )
    .fetch_all(&mut *db)
    .await
    .unwrap();
    assert_eq!(
        indexes,
        [
            "administrative_units_v1_slug_idx",
            "administrative_units_v2_slug_en_idx"
        ],
        "catalog slug indexes missing"
    );
}

pub(super) async fn historical_rows(db: &mut PgConnection, level: i16) -> Vec<Value> {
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

pub(super) const V2_PROVINCES: &str =
    "SELECT json_build_object('level', u.level, 'code', u.code, 'name', u.name, 'full_name', u.full_name,
            'type', u.type, 'parent_code', u.parent_code, 'slug', u.slug, 'reported_child_count', p.reported_child_count)
     FROM administrative_units_v2 u LEFT JOIN province_details_v2 p ON p.unit_id = u.id
     WHERE u.level = 1 ORDER BY u.code";
pub(super) const V2_WARDS: &str =
    "SELECT json_build_object('level', u.level, 'code', u.code, 'name', u.name, 'full_name', u.full_name,
            'type', u.type, 'parent_code', u.parent_code, 'slug', u.slug, 'postal_code', w.postal_code,
            'area_km2', w.area_km2, 'reported_population', w.reported_population, 'source_citation', d.source_citation)
     FROM administrative_units_v2 u
     LEFT JOIN ward_details_v2 w ON w.unit_id = u.id LEFT JOIN legal_documents_v2 d ON d.id = w.legal_document_id
     WHERE u.level = 2 ORDER BY u.code";

pub(super) async fn database_rows(db: &mut PgConnection, statement: &str) -> Vec<Value> {
    sqlx::query_scalar(statement).fetch_all(db).await.unwrap()
}

pub(super) async fn database_image(db: &mut PgConnection, statement: &str) -> Value {
    sqlx::query_scalar(statement).fetch_one(db).await.unwrap()
}

pub(super) async fn assert_database(
    db: &mut PgConnection,
    v1: &[Vec<Value>; 3],
    v2: &[Vec<Value>; 2],
) {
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

pub(super) async fn seed_legacy(db: &mut PgConnection) {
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

pub(super) async fn legacy_image(db: &mut PgConnection) -> Value {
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

pub(super) async fn check_upgrade(
    h: &Harness,
    db: &mut PgConnection,
    migrations: &Path,
    pre_seed: &Path,
) {
    let old = h.scratch.path().join("legacy-migrations");
    std::fs::create_dir(&old).unwrap();
    for file in MIGRATIONS {
        std::fs::copy(migrations.join(file), old.join(file)).unwrap();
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

    std::fs::copy(migrations.join(MIGRATION_6), old.join(MIGRATION_6)).unwrap();
    h.migrate(&old, 0).await;
    let before_rename = tracking(db).await;
    assert_tracking(&before_rename, 6);
    assert_eq!(&before_rename[..5], first.as_slice());
    let old_units: i64 =
        sqlx::query_scalar("SELECT 'public.administrative_units'::regclass::oid::bigint")
            .fetch_one(&mut *db)
            .await
            .unwrap();

    std::fs::copy(migrations.join(MIGRATION_7), old.join(MIGRATION_7)).unwrap();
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

    std::fs::copy(migrations.join(MIGRATION_8), old.join(MIGRATION_8)).unwrap();
    h.migrate(&old, 0).await;
    let before_align = tracking(db).await;
    assert_tracking(&before_align, 8);
    assert_eq!(&before_align[..7], before_share.as_slice());

    for file in [MIGRATION_9, MIGRATION_10] {
        std::fs::copy(migrations.join(file), old.join(file)).unwrap();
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

    h.migrate(pre_seed, 0).await;
    let upgraded = tracking(db).await;
    assert_tracking(&upgraded, PRE_SEED_VERSION);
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
    h.migrate(pre_seed, 0).await;
    assert_eq!(tracking(db).await, upgraded);
    h.migrate(migrations, 0).await;
    assert_seed_tracking(&tracking(db).await, &upgraded);
    assert_eq!(
        database_image(db, retained_columns).await,
        before_image,
        "seed changed an existing catalog"
    );
    assert_catalog_schema(db).await;
    assert_slug_indexes(db).await;

    let provinces = [
        serde_json::json!({"level":1, "code":"00", "name":"Số Không", "full_name":"Tỉnh Số Không", "type":"province",
               "parent_code":null, "slug":"so-khong", "reported_child_count":1}),
        serde_json::json!({"level":1, "code":"01", "name":"Mẫu", "full_name":"Thành phố Mẫu", "type":"central_city",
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
                serde_json::json!({"level":level, "code":code, "name":"Di sản", "full_name":full_name,
                     "type":kind, "parent_code":parent, "slug":"di-san"}),
            ],
        );
    }
}

pub(super) async fn check_fresh(
    h: &Harness,
    db: &mut PgConnection,
    migrations: &Path,
    pre_seed: &Path,
) -> PathBuf {
    h.migrate(pre_seed, 0).await;
    let schema = tracking(db).await;
    assert_tracking(&schema, PRE_SEED_VERSION);
    assert_catalog_schema(db).await;

    let mut server = Server::start(h).await;
    let mut sql_server = Server::start_with_config(h, 0, 0).await;
    server.check_empty().await;
    sql_server.check_empty().await;

    h.migrate(migrations, 0).await;
    let installed = tracking(db).await;
    assert_seed_tracking(&installed, &schema);
    assert_slug_indexes(db).await;
    server.wait_for_import().await;
    sql_server.wait_for_import().await;
    let data = h.scratch.path().join("seed-export");
    h.catalog("export", &data, 0).await;
    h.migrate(migrations, 0).await;
    assert_eq!(tracking(db).await, installed);

    let mut tx = db.begin().await.unwrap();
    for file in SEED_MIGRATIONS {
        let sql = std::fs::read_to_string(migrations.join(file)).unwrap();
        sqlx::raw_sql(&sql).execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();
    let v1 = harness::source(&data.join("v1"), V1_FILES, [63, 696, 10035]);
    let v2 = harness::source(&data.join("v2"), V2_FILES, [34, 3321]);
    assert_database(db, &v1, &v2).await;

    execute(
        db,
        "DELETE FROM public.administrative_units_v1;
         DELETE FROM public.administrative_units_v2",
    )
    .await;
    let partial = h.scratch.path().join("partial");
    std::fs::create_dir(&partial).unwrap();
    std::fs::rename(data.join("v1"), partial.join("v1")).unwrap();
    let failed = h.catalog("import-all", &partial, 1).await;
    std::fs::rename(partial.join("v1"), data.join("v1")).unwrap();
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
    data
}
