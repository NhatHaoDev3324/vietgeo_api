use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection};
use std::{
    env, fs,
    net::{IpAddr, SocketAddr, TcpListener},
    path::{Path, PathBuf},
    process::{self, Command, Output},
    time::Duration,
};
use tokio::time::timeout;
use url::{Host, Url};

#[path = "postgres_dataset/api.rs"]
mod api;

const MIGRATE: &str = env!("CARGO_BIN_EXE_migrate_database");
const IMPORT: &str = env!("CARGO_BIN_EXE_import_dataset");
const API: &str = env!("CARGO_BIN_EXE_vietgeo_api");
const A: &str = "vietgeo-2026-11-02";
const B: &str = "verify-b";
const A_SHA: &str = "59d60686f59a259ebde7088548ee5ac166d99b729a25e420845d0806419ef34f";
const WRONG_SHA: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const FILES: [&str; 4] = [
    "manifest.json",
    "provinces.json",
    "mappings.json",
    "wards.json",
];
const MIGRATIONS: [&str; 4] = [
    "0001_create_dataset_registry.sql",
    "0002_create_administrative_units.sql",
    "0003_create_administrative_history.sql",
    "0004_retire_dataset_source_metadata.sql",
];
const WAIT: Duration = Duration::from_secs(20);

struct Harness {
    url: String,
    scratch: PathBuf,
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
        let (database, server, tracked): (String, Option<String>, bool) = sqlx::query_as(
            "SELECT current_database()::text, host(inet_server_addr()), EXISTS (
                SELECT 1 FROM pg_catalog.pg_class WHERE relname = '_sqlx_migrations'
             )",
        )
        .fetch_one(&mut db)
        .await
        .unwrap();
        assert_eq!(database, "vietgeo_verify");
        assert!(server.is_some_and(|addr| addr.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())));
        assert!(!tracked, "use a fresh database without _sqlx_migrations");

        let scratch =
            PathBuf::from(env::var_os("VIETGEO_TEST_SCRATCH").expect("set VIETGEO_TEST_SCRATCH"))
                .canonicalize()
                .expect("test scratch directory must exist");
        assert!(
            !scratch.starts_with(repo.canonicalize().unwrap()),
            "scratch must be outside the repository"
        );
        let scratch = scratch.join(format!("vietgeo-acceptance-{}", process::id()));
        fs::create_dir(&scratch).unwrap();
        (Self { url, scratch }, db)
    }

    fn command(&self, executable: &str) -> Command {
        let mut command = Command::new(executable);
        command
            .current_dir(&self.scratch)
            .env("DATABASE_URL", &self.url)
            .env("APP_HOST", "127.0.0.1")
            .env("APP_PORT", "0");
        command
    }

    async fn migrate(&self, dir: &Path, code: i32) -> Output {
        let mut command = self.command(MIGRATE);
        command.arg(dir);
        let output = run(command).await;
        expect_exit(&output, code, "migrate_database");
        output
    }

    async fn import(
        &self,
        mode: &str,
        data: &Path,
        version: &str,
        flags: &[&str],
        code: i32,
    ) -> Value {
        let mut command = self.command(IMPORT);
        command
            .args([mode, "--data"])
            .arg(data)
            .args(["--version", version])
            .args(flags);
        let output = run(command).await;
        expect_exit(&output, code, version);
        let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "{mode} {version}: expected one JSON report: {error}; stdout: {}",
                String::from_utf8_lossy(&output.stdout)
            )
        });
        assert_eq!(report["version"], version);
        report
    }

    async fn apply(
        &self,
        data: &Path,
        version: &str,
        base: &str,
        sha: &str,
        failure: Option<&str>,
    ) -> Value {
        let report = self
            .import(
                "apply",
                data,
                version,
                &["--expect-active", base, "--expect-sha256", sha],
                if failure.is_some() { 1 } else { 0 },
            )
            .await;
        if let Some(code) = failure {
            expect_failure(&report, code);
        }
        report
    }
}

async fn run(command: Command) -> Output {
    let mut command = tokio::process::Command::from(command);
    command.kill_on_drop(true);
    timeout(WAIT, command.output())
        .await
        .expect("child process timed out")
        .expect("could not run child process")
}

fn expect_exit(output: &Output, code: i32, label: &str) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "{label}: stderr: {}\nstdout: {}",
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout)
    );
}

fn expect_failure(report: &Value, code: &str) {
    assert_eq!(report["status"], "failed", "{report}");
    assert_eq!(report["error"]["code"], code, "{report}");
}

fn counts(added: i32, changed: i32, absent: i32, unchanged: i32) -> Value {
    json!({"added": added, "changed": changed, "absent": absent, "unchanged": unchanged})
}

fn expect_skip(report: &Value, active: &str) {
    assert_eq!(report["status"], "skipped", "{report}");
    assert_eq!(report["base_version"], active);
    assert_eq!(report["counts"], counts(0, 0, 0, 0));
}

async fn audit(db: &mut PgConnection, report: &Value, published: Option<&str>) -> Value {
    let entry: Value = sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'status', r.status, 'base', b.version_key, 'dataset', v.version_key,
            'finished', r.finished_at IS NOT NULL AND r.finished_at >= r.started_at,
            'sha256', encode(r.input_sha256, 'hex'), 'failure_code', r.failure_code,
            'counts', jsonb_build_object('added', r.added_count, 'changed', r.changed_count,
                                         'absent', r.absent_count, 'unchanged', r.unchanged_count),
            'report', r.report)
         FROM dataset_import_runs r
         LEFT JOIN dataset_versions b ON b.id = r.base_dataset_version_id
         LEFT JOIN dataset_versions v ON v.id = r.dataset_version_id
         WHERE r.requested_version_key = $1 ORDER BY r.id DESC LIMIT 1",
    )
    .bind(report["version"].as_str().unwrap())
    .fetch_one(db)
    .await
    .unwrap();
    assert_eq!(entry["status"], report["status"]);
    assert_eq!(entry["dataset"], json!(published));
    assert_eq!(entry["finished"], true);
    assert_eq!(entry["failure_code"], report["error"]["code"]);
    assert_eq!(entry["report"], *report);
    if published.is_some() {
        assert_eq!(entry["counts"], report["counts"]);
        assert_eq!(entry["base"], report["base_version"]);
        assert_eq!(entry["sha256"], report["sha256"]);
    }
    entry
}

async fn run_count(db: &mut PgConnection) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM dataset_import_runs")
        .fetch_one(db)
        .await
        .unwrap()
}

async fn inventory(db: &mut PgConnection) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'active', (SELECT v.version_key FROM dataset_state s
                       LEFT JOIN dataset_versions v ON v.id = s.active_dataset_version_id WHERE s.singleton),
            'states', (SELECT count(*) FROM dataset_state),
            'versions', (SELECT count(*) FROM dataset_versions),
            'files', (SELECT count(*) FROM dataset_files),
            'units', (SELECT count(*) FROM administrative_units),
            'provinces', (SELECT count(*) FROM province_profiles),
            'wards', (SELECT count(*) FROM ward_profiles),
            'mappings', (SELECT count(*) FROM administrative_mappings),
            'citations', (SELECT count(*) FROM legal_documents),
            'events', (SELECT count(*) FROM administrative_change_events),
            'edges', (SELECT count(*) FROM administrative_change_edges))",
    )
    .fetch_one(db)
    .await
    .unwrap()
}

async fn snapshot(db: &mut PgConnection, key: &str) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'current_provinces', (SELECT count(*) FROM administrative_units
                                  WHERE dataset_version_id = v.id AND catalog = 'current' AND level = 1),
            'current_wards', (SELECT count(*) FROM administrative_units
                              WHERE dataset_version_id = v.id AND catalog = 'current' AND level = 2),
            'legacy_wards', (SELECT count(*) FROM administrative_units
                             WHERE dataset_version_id = v.id AND catalog = 'legacy' AND level = 2),
            'mappings', (SELECT count(*) FROM administrative_mappings WHERE dataset_version_id = v.id),
            'unresolved', (SELECT count(*) FROM administrative_mappings
                           WHERE dataset_version_id = v.id AND from_unit_id IS NULL),
            'files', (SELECT count(*) FROM dataset_files WHERE dataset_version_id = v.id),
            'hash', encode(v.content_sha256, 'hex'), 'effective_on', v.effective_on,
            'effective_source_url', v.effective_source_url)
         FROM dataset_versions v WHERE v.version_key = $1",
    )
    .bind(key)
    .fetch_one(db)
    .await
    .unwrap()
}

fn expected_snapshot(wards: i64, legacy: i64, mappings: i64, hash: &str) -> Value {
    json!({"current_provinces": 34, "current_wards": wards, "legacy_wards": legacy,
        "mappings": mappings, "unresolved": 32, "files": 4, "hash": hash,
        "effective_on": null, "effective_source_url": null})
}

type TrackingRow = (i64, bool, i32, Vec<u8>, String);

async fn tracking(db: &mut PgConnection) -> Vec<TrackingRow> {
    sqlx::query_as(
        "SELECT version, success, octet_length(checksum), checksum, installed_on::text
         FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(db)
    .await
    .unwrap()
}

async fn check_migrations(h: &Harness, db: &mut PgConnection, dir: &Path) {
    tokio::join!(h.migrate(dir, 0), h.migrate(dir, 0));
    let first = tracking(db).await;
    assert_eq!(
        first.iter().map(|r| (r.0, r.1, r.2)).collect::<Vec<_>>(),
        [(1, true, 48), (2, true, 48), (3, true, 48), (4, true, 48)]
    );
    h.migrate(dir, 0).await;
    assert_eq!(tracking(db).await, first);

    let copy = h.scratch.join("migrations");
    fs::create_dir(&copy).unwrap();
    for file in MIGRATIONS {
        fs::copy(dir.join(file), copy.join(file)).unwrap();
    }
    let mut changed = b"-- checksum verification probe\n".to_vec();
    changed.extend(fs::read(dir.join(MIGRATIONS[0])).unwrap());
    fs::write(copy.join(MIGRATIONS[0]), changed).unwrap();
    let mismatch = h.migrate(&copy, 1).await;
    let diagnostic = String::from_utf8_lossy(&mismatch.stderr);
    assert!(
        diagnostic.contains('1') && diagnostic.contains("modified"),
        "{diagnostic}"
    );
    assert_eq!(tracking(db).await, first);

    fs::copy(dir.join(MIGRATIONS[0]), copy.join(MIGRATIONS[0])).unwrap();
    fs::write(
        copy.join("0005_verify_failure.sql"),
        "CREATE TABLE vetgeo_verify_probe (id int); SELECT 1/0;\n",
    )
    .unwrap();
    let failed = h.migrate(&copy, 1).await;
    assert!(
        String::from_utf8_lossy(&failed.stderr).contains("migration 5: PostgreSQL SQLSTATE 22012")
    );
    let probe_rolled_back: bool =
        sqlx::query_scalar("SELECT to_regclass('vetgeo_verify_probe') IS NULL")
            .fetch_one(&mut *db)
            .await
            .unwrap();
    assert!(probe_rolled_back);
    assert_eq!(tracking(db).await, first);
    h.migrate(dir, 0).await;
    assert_eq!(tracking(db).await, first);
    println!(
        "1. Migrations {:?}: parallel apply, exact replay, checksum rejection, DDL rollback (22012)",
        first.iter().map(|r| r.0).collect::<Vec<_>>()
    );
}

async fn check_snapshot_a(db: &mut PgConnection) -> Value {
    let actual = snapshot(db, A).await;
    assert_eq!(actual, expected_snapshot(3321, 10031, 10618, A_SHA));
    let anomalies: (i64, i64, i64, i64, i64) = sqlx::query_as(
        "WITH units AS (
            SELECT u.* FROM administrative_units u JOIN dataset_versions v ON v.id = u.dataset_version_id
            WHERE v.version_key = $1
         ), wards_by_parent AS (
            SELECT parent_id, count(*) AS n FROM units WHERE catalog = 'current' AND level = 2 GROUP BY parent_id
         ) SELECT
            (SELECT count(*) FROM (SELECT level, code FROM units WHERE catalog = 'current'
                                  GROUP BY level, code HAVING count(*) > 1) duplicates),
            (SELECT count(*) FROM units WHERE btrim(name) = ''
                 OR (level = 1 AND code !~ '^[0-9]{2}$') OR (level = 2 AND code !~ '^[0-9]{5}$')),
            (SELECT count(*) FROM units child LEFT JOIN units p
                 ON p.id = child.parent_id AND p.catalog = 'current' AND p.level = 1
                 WHERE child.catalog = 'current' AND child.level = 2 AND p.id IS NULL),
            (SELECT count(*) FROM administrative_mappings m JOIN dataset_versions v ON v.id = m.dataset_version_id
                 LEFT JOIN units f ON f.id = m.from_unit_id AND f.catalog = 'legacy' AND f.level = m.level
                 LEFT JOIN units t ON t.id = m.to_unit_id AND t.catalog = 'current' AND t.level = m.level
                 WHERE v.version_key = $1 AND (t.id IS NULL OR (m.from_unit_id IS NOT NULL AND f.id IS NULL))),
            (SELECT count(*) FROM units u LEFT JOIN province_profiles p ON p.unit_id = u.id
                 LEFT JOIN wards_by_parent w ON w.parent_id = u.id
                 WHERE u.catalog = 'current' AND u.level = 1 AND p.reported_ward_count IS DISTINCT FROM COALESCE(w.n, 0))",
    )
    .bind(A)
    .fetch_one(&mut *db)
    .await
    .unwrap();
    assert_eq!(anomalies, (0, 0, 0, 0, 0));
    assert_eq!(population(db, A, "20333").await, None);

    let split: Vec<String> = sqlx::query_scalar(
        "SELECT t.code FROM administrative_mappings m JOIN dataset_versions v ON v.id = m.dataset_version_id
         JOIN administrative_units f ON f.id = m.from_unit_id
         JOIN administrative_units t ON t.id = m.to_unit_id
         WHERE v.version_key = $1 AND f.code = '00007' ORDER BY t.code",
    ).bind(A).fetch_all(&mut *db).await.unwrap();
    assert_eq!(split, ["00008", "00025"]);
    let same_code: Vec<(bool, String, String)> = sqlx::query_as(
        "SELECT f.id <> t.id, f.name, t.name FROM administrative_mappings m
         JOIN dataset_versions v ON v.id = m.dataset_version_id
         JOIN administrative_units f ON f.id = m.from_unit_id
         JOIN administrative_units t ON t.id = m.to_unit_id
         WHERE v.version_key = $1 AND f.code = '00008' AND t.code = '00008'",
    )
    .bind(A)
    .fetch_all(&mut *db)
    .await
    .unwrap();
    assert_eq!(
        same_code,
        [(
            true,
            "Phường Liễu Giai".to_owned(),
            "Phường Ngọc Hà".to_owned()
        )]
    );
    let dated: Vec<(String, Option<String>, i64)> = sqlx::query_as(
        "SELECT m.scope_text, m.source_until_on::text, count(*) FROM administrative_mappings m
         JOIN dataset_versions v ON v.id = m.dataset_version_id
         WHERE v.version_key = $1 AND m.from_unit_id IS NULL AND m.scope_text IN ('đến 30/4/2026', 'đến 20/9/2026')
         GROUP BY m.scope_text, m.source_until_on ORDER BY m.source_until_on",
    ).bind(A).fetch_all(&mut *db).await.unwrap();
    assert_eq!(
        dated,
        [
            ("đến 30/4/2026".to_owned(), Some("2026-04-30".to_owned()), 9),
            (
                "đến 20/9/2026".to_owned(),
                Some("2026-09-20".to_owned()),
                10
            ),
        ]
    );
    actual
}

async fn population(db: &mut PgConnection, version: &str, ward: &str) -> Option<i64> {
    sqlx::query_scalar(
        "SELECT p.reported_population FROM ward_profiles p JOIN administrative_units u ON u.id = p.unit_id
         JOIN dataset_versions v ON v.id = p.dataset_version_id WHERE v.version_key = $1 AND u.code = $2",
    ).bind(version).bind(ward).fetch_one(db).await.unwrap()
}

async fn preview_and_publish_a(h: &Harness, db: &mut PgConnection, data: &Path) -> (Value, Value) {
    let empty = inventory(db).await;
    assert_eq!(
        empty,
        json!({"active": null, "states": 1, "versions": 0, "files": 0, "units": 0,
        "provinces": 0, "wards": 0, "mappings": 0, "citations": 0, "events": 0, "edges": 0})
    );
    assert_eq!(run_count(db).await, 0);
    let plan = h.import("plan", data, A, &[], 0).await;
    assert_eq!(plan["status"], "planned");
    assert_eq!(plan["base_version"], Value::Null);
    assert_eq!(plan["sha256"], A_SHA);
    assert_eq!(plan["counts"], counts(3355, 0, 0, 0));
    assert_eq!(
        plan["mapping_counts"],
        json!({"added": 10618, "absent": 0, "resolved": 10586, "unresolved": 32})
    );
    assert_eq!(
        plan["metadata"],
        json!({"built_on": "2026-11-02", "law_coverage_through": "2026-09-20",
        "effective_on": null, "effective_source_url": null})
    );
    let warnings = plan["warnings"].as_array().unwrap();
    assert_eq!(
        warnings
            .iter()
            .filter(|w| w["code"] == "unresolved_origin")
            .count(),
        32
    );
    assert!(
        warnings
            .contains(&json!({"code": "missing_population", "file": "wards.json", "row": 1867}))
    );
    assert_eq!(run_count(db).await, 0);
    assert_eq!(inventory(db).await, empty);

    let applied = h
        .apply(data, A, "none", plan["sha256"].as_str().unwrap(), None)
        .await;
    assert_eq!(applied["status"], "succeeded");
    for field in [
        "base_version",
        "sha256",
        "counts",
        "unit_diffs",
        "mapping_counts",
        "metadata",
        "warnings",
    ] {
        assert_eq!(
            applied[field], plan[field],
            "apply differs from preview: {field}"
        );
    }
    audit(db, &applied, Some(A)).await;
    assert_eq!(run_count(db).await, 1);
    let actual = inventory(db).await;
    assert_eq!(
        actual,
        json!({"active": A, "states": 1, "versions": 1, "files": 4, "units": 13386,
        "provinces": 34, "wards": 3321, "mappings": 10618, "citations": 34, "events": 0, "edges": 0})
    );
    let snapshot_a = check_snapshot_a(db).await;
    println!(
        "2. Read-only preview and published A: {snapshot_a}; citations={}, legal events={}",
        actual["citations"], actual["events"]
    );
    (actual, snapshot_a)
}

fn copy_fixture(data: &Path, scratch: &Path, name: &str) -> PathBuf {
    let fixture = scratch.join(name);
    fs::create_dir(&fixture).unwrap();
    for file in FILES {
        fs::copy(data.join(file), fixture.join(file)).unwrap();
    }
    fixture
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn rows(doc: &mut Value) -> &mut Vec<Value> {
    doc.as_array_mut().unwrap()
}

fn rewrite(dir: &Path, file: &str, edit: impl FnOnce(&mut Value)) {
    let path = dir.join(file);
    let mut doc = read_json(&path);
    edit(&mut doc);
    let bytes = serde_json::to_vec(&doc).unwrap();
    fs::write(path, &bytes).unwrap();
    if let Some(key) = file.strip_suffix(".json").filter(|&key| key != "manifest") {
        let manifest = dir.join("manifest.json");
        let mut meta = read_json(&manifest);
        meta["files"][key]["rows"] = json!(rows(&mut doc).len());
        meta["files"][key]["bytes"] = json!(bytes.len());
        fs::write(manifest, serde_json::to_vec(&meta).unwrap()).unwrap();
    }
}

fn fingerprint(dir: &Path) -> (String, [[u8; 32]; 4]) {
    let mut aggregate = Sha256::new();
    aggregate.update(b"vietgeo-dataset-format-4\0");
    let digests = FILES.map(|file| {
        let bytes = fs::read(dir.join(file)).unwrap();
        let digest: [u8; 32] = Sha256::digest(&bytes).into();
        aggregate.update((file.len() as u16).to_be_bytes());
        aggregate.update(file.as_bytes());
        aggregate.update((bytes.len() as u64).to_be_bytes());
        aggregate.update(digest);
        digest
    });
    (format!("{:x}", aggregate.finalize()), digests)
}

async fn replay_and_invalid_inputs(
    h: &Harness,
    db: &mut PgConnection,
    data: &Path,
    before: &Value,
) {
    let initial_runs = run_count(db).await;
    let skipped = h.apply(data, A, "none", A_SHA, None).await;
    expect_skip(&skipped, A);
    audit(db, &skipped, Some(A)).await;
    assert_eq!(run_count(db).await, initial_runs + 1);
    assert_eq!(&inventory(db).await, before);

    let cases = [
        ("numeric-code", "wards.json", Some("code"), Some(1)),
        ("duplicate-code", "wards.json", Some("code"), Some(2)),
        ("missing-parent", "wards.json", Some("parent_code"), Some(1)),
        ("missing-target", "mappings.json", Some("to_code"), Some(1)),
        ("blank-name", "provinces.json", Some("name"), Some(1)),
        ("missing-file", "wards.json", None, None),
        ("wrong-bytes", "wards.json", Some("bytes"), None),
        ("wrong-rows", "wards.json", Some("rows"), None),
        (
            "duplicate-claim",
            "mappings.json",
            Some("scope_text"),
            Some(10619),
        ),
    ];
    for (version, file, field, row) in cases {
        let fixture = copy_fixture(data, &h.scratch, version);
        let sha = if version == "missing-file" {
            fs::remove_file(fixture.join(file)).unwrap();
            WRONG_SHA.to_owned()
        } else if matches!(version, "wrong-bytes" | "wrong-rows") {
            let field = field.unwrap();
            rewrite(&fixture, "manifest.json", |doc| {
                let value = &mut doc["files"]["wards"][field];
                *value = json!(value.as_u64().unwrap() + 1);
            });
            fingerprint(&fixture).0
        } else {
            rewrite(&fixture, file, |doc| {
                let rows = rows(doc);
                match version {
                    "numeric-code" => rows[0]["code"] = json!(4),
                    "duplicate-code" => rows[1]["code"] = rows[0]["code"].clone(),
                    "missing-parent" => rows[0]["parent_code"] = json!("00"),
                    "missing-target" => rows[0]["to_code"] = json!("99999"),
                    "blank-name" => rows[0]["name"] = json!(" \t "),
                    "duplicate-claim" => rows.push(rows[0].clone()),
                    _ => unreachable!(),
                }
            });
            fingerprint(&fixture).0
        };
        let report = h
            .apply(&fixture, version, A, &sha, Some("invalid_input"))
            .await;
        assert_eq!(report["error"]["file"], file);
        assert_eq!(report["error"]["field"], json!(field));
        assert_eq!(report["error"]["row"], json!(row));
        let entry = audit(db, &report, None).await;
        assert_eq!(entry["base"], A);
        assert_eq!(
            &inventory(db).await,
            before,
            "invalid fixture {version} changed published data"
        );
    }
    for (version, sha, code) in [
        ("bad-sha", WRONG_SHA, "source_changed"),
        ("same-bytes", A_SHA, "version_conflict"),
    ] {
        let report = h.apply(data, version, A, sha, Some(code)).await;
        assert_eq!(report["sha256"], A_SHA);
        let entry = audit(db, &report, None).await;
        assert_eq!(entry["sha256"], A_SHA);
    }
    let effective_conflict = h
        .import(
            "apply",
            data,
            A,
            &[
                "--expect-active",
                A,
                "--expect-sha256",
                A_SHA,
                "--effective-on",
                "2026-11-02",
                "--effective-source",
                "https://example.com/evidence",
            ],
            1,
        )
        .await;
    expect_failure(&effective_conflict, "version_conflict");
    audit(db, &effective_conflict, None).await;

    let older = copy_fixture(data, &h.scratch, "older-snapshot");
    rewrite(&older, "manifest.json", |doc| {
        doc["built_on"] = json!("2026-11-01")
    });
    let report = h
        .apply(
            &older,
            "older-snapshot",
            A,
            &fingerprint(&older).0,
            Some("older_snapshot"),
        )
        .await;
    audit(db, &report, None).await;
    let mut bad = h.command(IMPORT);
    bad.args(["plan", "--data"]).arg(data).args([
        "--version",
        "bad-flags",
        "--version",
        "duplicate",
    ]);
    let output = run(bad).await;
    expect_exit(&output, 2, "duplicate --version");
    assert!(output.stdout.is_empty() && String::from_utf8_lossy(&output.stderr).contains("Usage:"));
    assert_eq!(
        run_count(db).await,
        initial_runs + 1 + cases.len() as i64 + 4
    );
    assert_eq!(&inventory(db).await, before);
    println!(
        "3. Replay skipped; input failures audited; digest, key, manifest, age and CLI guards held"
    );
}

async fn rollback_and_publish_b(
    h: &Harness,
    db: &mut PgConnection,
    data: &Path,
    before: &Value,
    snapshot_a: &Value,
) -> (PathBuf, String, Value) {
    let fixture = copy_fixture(data, &h.scratch, B);
    rewrite(&fixture, "provinces.json", |doc| {
        let province = rows(doc).iter_mut().find(|r| r["code"] == "01").unwrap();
        province["reported_ward_count"] = json!(125);
    });
    rewrite(&fixture, "wards.json", |doc| {
        let rows = rows(doc);
        rows.retain(|r| r["code"] != "00004");
        let ward = rows.iter_mut().find(|r| r["code"] == "00008").unwrap();
        ward["reported_population"] = json!(93537);
    });
    rewrite(&fixture, "mappings.json", |doc| {
        rows(doc).retain(|r| r["to_code"] != "00004")
    });
    let (sha, file_hashes) = fingerprint(&fixture);
    let runs_before_plan = run_count(db).await;
    let plan = h.import("plan", &fixture, B, &[], 0).await;
    assert_eq!(plan["status"], "planned");
    assert_eq!(plan["sha256"], sha);
    assert_eq!(plan["base_version"], A);
    assert_eq!(plan["counts"], counts(0, 2, 1, 3352));
    assert_eq!(
        plan["unit_diffs"],
        json!([
            {"level": 1, "code": "01", "kind": "changed"},
            {"level": 2, "code": "00004", "kind": "absent"},
            {"level": 2, "code": "00008", "kind": "changed"},
        ])
    );
    assert_eq!(
        plan["mapping_counts"],
        json!({"added": 0, "absent": 10, "resolved": 10576, "unresolved": 32})
    );
    assert_eq!(run_count(db).await, runs_before_plan);
    assert_eq!(&inventory(db).await, before);

    let stale = h.apply(&fixture, B, "none", &sha, Some("stale_base")).await;
    let entry = audit(db, &stale, None).await;
    assert_eq!(entry["base"], A);
    assert_eq!(&inventory(db).await, before);

    sqlx::raw_sql(
        "CREATE FUNCTION vetgeo_verify_forced_rollback() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             IF NOT EXISTS (SELECT 1 FROM dataset_versions WHERE id = NEW.dataset_version_id) THEN
                 RAISE EXCEPTION USING ERRCODE = '55000', MESSAGE = 'publish did not reach dataset insertion';
             END IF;
             RAISE EXCEPTION USING ERRCODE = '23514', MESSAGE = 'vetgeo_verify_forced_rollback';
         END;
         $$;
         CREATE TRIGGER vetgeo_verify_forced_rollback BEFORE INSERT ON administrative_mappings
         FOR EACH ROW EXECUTE FUNCTION vetgeo_verify_forced_rollback();",
    ).execute(&mut *db).await.unwrap();
    let forced = h.apply(&fixture, B, A, &sha, Some("database_error")).await;
    sqlx::raw_sql(
        "DROP TRIGGER vetgeo_verify_forced_rollback ON administrative_mappings;
         DROP FUNCTION vetgeo_verify_forced_rollback();",
    )
    .execute(&mut *db)
    .await
    .unwrap();
    assert_eq!(forced["error"]["sqlstate"], "23514");
    let entry = audit(db, &forced, None).await;
    assert_eq!(entry["report"]["error"]["sqlstate"], "23514");
    assert_eq!(entry["sha256"], sha);
    assert_eq!(
        &inventory(db).await,
        before,
        "partial writes survived publish rollback"
    );

    let success = h.apply(&fixture, B, A, &sha, None).await;
    assert_eq!(success["status"], "succeeded");
    for field in [
        "base_version",
        "sha256",
        "counts",
        "unit_diffs",
        "mapping_counts",
    ] {
        assert_eq!(success[field], plan[field]);
    }
    audit(db, &success, Some(B)).await;
    let actual = snapshot(db, B).await;
    assert_eq!(actual, expected_snapshot(3320, 10029, 10608, &sha));
    assert_eq!(&snapshot(db, A).await, snapshot_a);
    let ward_preserved: Vec<String> = sqlx::query_scalar(
        "SELECT v.version_key FROM administrative_units u JOIN dataset_versions v ON v.id = u.dataset_version_id
         WHERE u.catalog = 'current' AND u.level = 2 AND u.code = '00004' ORDER BY v.version_key",
    ).fetch_all(&mut *db).await.unwrap();
    assert_eq!(ward_preserved, [A]);
    assert_eq!(population(db, A, "00008").await, Some(93536));
    assert_eq!(population(db, B, "00008").await, Some(93537));
    let published = inventory(db).await;
    assert_eq!(
        published,
        json!({"active": B, "states": 1, "versions": 2, "files": 8, "units": 26769,
        "provinces": 68, "wards": 6641, "mappings": 21226, "citations": 34, "events": 0, "edges": 0})
    );
    let replay = h.apply(data, A, "none", A_SHA, None).await;
    expect_skip(&replay, B);
    audit(db, &replay, Some(A)).await;
    assert_eq!(inventory(db).await, published);
    assert_eq!(
        fingerprint(&fixture).1,
        file_hashes,
        "import modified scratch fixture B"
    );
    println!(
        "4. Stale base rejected; forced 23514 rolled back; published B: {actual}; A preserved and replay not activated"
    );
    (fixture, sha, published)
}

fn loopback_listener() -> TcpListener {
    TcpListener::bind("127.0.0.1:0").unwrap()
}

fn unused_address() -> SocketAddr {
    loopback_listener().local_addr().unwrap()
}

async fn check_unavailable_database(h: &Harness) {
    let occupied_api = loopback_listener();
    let bad_db = unused_address();
    let secret = "vietgeo-acceptance-redaction-probe";
    let bad_url = format!("postgresql://postgres:{secret}@{bad_db}/vietgeo_verify?sslmode=disable");
    let mut command = h.command(API);
    command.env("DATABASE_URL", &bad_url).env(
        "APP_PORT",
        occupied_api.local_addr().unwrap().port().to_string(),
    );
    let output = run(command).await;
    for bytes in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(bytes);
        assert!(
            !text.contains(&bad_url) && !text.contains(secret),
            "API leaked test connection credentials"
        );
    }
    expect_exit(
        &output,
        1,
        "API with unreachable database and occupied HTTP port",
    );
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(
        diagnostic.contains("PostgreSQL connection timed out")
            || diagnostic.contains("PostgreSQL connection failed")
    );
    assert!(output.stdout.is_empty());
    drop(occupied_api);
}

async fn mutex_and_api(
    h: &Harness,
    db: &mut PgConnection,
    fixture: &Path,
    sha: &str,
    published: &Value,
) {
    sqlx::query("INSERT INTO dataset_import_runs (requested_version_key, status) VALUES ('verify-interrupted', 'running')")
        .execute(&mut *db).await.unwrap();
    let runs = run_count(db).await;
    let mut lock = PgConnection::connect(&h.url).await.unwrap();
    let acquired: bool =
        sqlx::query_scalar("SELECT pg_try_advisory_lock(382758176239285001::bigint)")
            .fetch_one(&mut lock)
            .await
            .unwrap();
    assert!(acquired);
    let busy = h.apply(fixture, B, A, sha, Some("import_busy")).await;
    assert_eq!(busy["status"], "failed");
    assert_eq!(run_count(db).await, runs);
    let still_running: String = sqlx::query_scalar(
        "SELECT status FROM dataset_import_runs WHERE requested_version_key = 'verify-interrupted'",
    )
    .fetch_one(&mut *db)
    .await
    .unwrap();
    assert_eq!(still_running, "running");
    lock.close().await.unwrap();

    let replay = h.apply(fixture, B, A, sha, None).await;
    expect_skip(&replay, B);
    audit(db, &replay, Some(B)).await;
    assert_eq!(run_count(db).await, runs + 1);
    let recovered: (String, Option<String>, bool, Option<String>) = sqlx::query_as(
        "SELECT status, failure_code, finished_at IS NOT NULL, report #>> '{error,code}'
         FROM dataset_import_runs WHERE requested_version_key = 'verify-interrupted'",
    )
    .fetch_one(&mut *db)
    .await
    .unwrap();
    assert_eq!(
        recovered,
        (
            "failed".to_owned(),
            Some("worker_interrupted".to_owned()),
            true,
            Some("worker_interrupted".to_owned()),
        )
    );
    assert_eq!(&inventory(db).await, published);
    api::published_snapshots(h, db).await;
    check_unavailable_database(h).await;
    println!(
        "5. Lock contention created no run; recovery audited interrupted run; GET / returned 200 JSON; DB failure preceded bind and redacted URL"
    );
}

async fn check_constraints(db: &mut PgConnection, published: &Value) {
    let a_id: i64 = sqlx::query_scalar("SELECT id FROM dataset_versions WHERE version_key = $1")
        .bind(A)
        .fetch_one(&mut *db)
        .await
        .unwrap();
    let b_id: i64 = sqlx::query_scalar("SELECT id FROM dataset_versions WHERE version_key = $1")
        .bind(B)
        .fetch_one(&mut *db)
        .await
        .unwrap();
    for (label, statement, state) in [
        ("cross-version parent", "UPDATE administrative_units SET parent_id = (
            SELECT id FROM administrative_units WHERE dataset_version_id = $1 AND catalog = 'current' AND level = 1 AND code = '01')
         WHERE dataset_version_id = $2 AND catalog = 'current' AND level = 2 AND code = '00008'", "23503"),
        ("cross-version mapping target", "UPDATE administrative_mappings SET to_unit_id = (
            SELECT id FROM administrative_units WHERE dataset_version_id = $1 AND catalog = 'current' AND level = 2 AND code = '00008')
         WHERE dataset_version_id = $2 AND source_row_number = (
            SELECT min(source_row_number) FROM administrative_mappings WHERE dataset_version_id = $2)", "23503"),
        ("duplicate current ward code", "UPDATE administrative_units SET code = '00025'
         WHERE dataset_version_id = $1 AND catalog = 'current' AND level = 2 AND code = '00008'", "23505"),
        ("invalid current ward code", "UPDATE administrative_units SET code = '00'
         WHERE dataset_version_id = $1 AND catalog = 'current' AND level = 2 AND code = '00008'", "23514"),
    ] {
        let mut tx = db.begin().await.unwrap();
        let query = if state == "23503" { sqlx::query(statement).bind(a_id).bind(b_id) }
            else { sqlx::query(statement).bind(b_id) };
        let result = query.execute(&mut *tx).await;
        tx.rollback().await.unwrap();
        let error = result.expect_err(label);
        assert_eq!(error.as_database_error().and_then(|e| e.code()).as_deref(), Some(state), "{label}: {error}");
    }
    assert_eq!(&inventory(db).await, published);
    println!(
        "6. Cross-snapshot parent/target checks returned 23503; duplicate/invalid codes returned 23505/23514; active and counts unchanged"
    );
}

#[tokio::test]
#[ignore = "requires a fresh loopback PostgreSQL database named vietgeo_verify"]
async fn postgres_dataset_end_to_end() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let data = repo.join("data");
    let before = fingerprint(&data);
    assert_eq!(before.0, A_SHA);
    let (h, mut db) = Harness::open(repo).await;
    check_migrations(&h, &mut db, &repo.join("migrations")).await;
    api::empty_registry(&h).await;
    let (published_a, snapshot_a) = preview_and_publish_a(&h, &mut db, &data).await;
    replay_and_invalid_inputs(&h, &mut db, &data, &published_a).await;
    let cache = api::CachedSnapshot::warm(&h, &mut db).await;
    let (fixture, sha_b, published_b) =
        rollback_and_publish_b(&h, &mut db, &data, &published_a, &snapshot_a).await;
    if let Some(cache) = cache {
        cache.after_publish(&mut db).await;
    }
    mutex_and_api(&h, &mut db, &fixture, &sha_b, &published_b).await;
    check_constraints(&mut db, &published_b).await;
    assert_eq!(fingerprint(&data), before, "canonical input files changed");
}
