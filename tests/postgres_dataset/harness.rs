use bigdecimal::BigDecimal;
use serde_json::Value;
use std::{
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

pub(super) const MIGRATE: &str = env!("CARGO_BIN_EXE_migrate_database");
pub(super) const CATALOG: &str = env!("CARGO_BIN_EXE_catalog_data");
pub(super) const API: &str = env!("CARGO_BIN_EXE_vietgeo_api");
pub(super) const WAIT: Duration = Duration::from_secs(20);

pub(super) struct Harness {
    pub(super) url: String,
    pub(super) scratch: TempDir,
}

impl Harness {
    pub(super) async fn open(repo: &Path) -> (Self, sqlx::PgConnection) {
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
        use sqlx::Connection;
        let mut db = timeout(WAIT, sqlx::PgConnection::connect(&url))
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

    pub(super) fn command(&self, executable: &str) -> Command {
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

    pub(super) async fn migrate(&self, dir: &Path, code: i32) -> Output {
        let mut command = self.command(MIGRATE);
        command.arg(dir);
        run(command, code, "migrate_database").await
    }

    pub(super) async fn catalog(&self, action: &str, dir: &Path, code: i32) -> Output {
        let mut command = self.command(CATALOG);
        command.arg(action).arg(dir);
        run(command, code, action).await
    }
}

pub(super) async fn run(command: Command, code: i32, label: &str) -> Output {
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

pub(super) fn code(row: &Value) -> &str {
    row["code"].as_str().unwrap()
}

pub(super) fn read_rows(path: &Path) -> Vec<Value> {
    serde_json::from_slice(
        &fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    )
    .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

pub(super) fn source<const N: usize>(
    dir: &Path,
    files: [&str; N],
    counts: [usize; N],
) -> [Vec<Value>; N] {
    std::array::from_fn(|i| {
        let mut rows = read_rows(&dir.join(files[i]));
        assert_eq!(rows.len(), counts[i], "{} row count", files[i]);
        rows.sort_unstable_by(|left, right| code(left).cmp(code(right)));
        assert!(rows.windows(2).all(|rows| code(&rows[0]) < code(&rows[1])));
        rows
    })
}

pub(super) fn assert_rows(label: &str, actual: &[Value], expected: &[Value]) {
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

pub(super) fn write_fixture(dir: &Path, file: &str, row: &Value) {
    fs::write(
        dir.join(file),
        serde_json::to_vec(std::slice::from_ref(row)).unwrap(),
    )
    .unwrap();
}
