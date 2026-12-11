use crate::dataset::models::{DatasetError, ImportReport};
use sqlx::{PgConnection, types::Json};

const IMPORT_LOCK: i64 = 382758176239285001;

pub(crate) async fn lock(conn: &mut PgConnection) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(IMPORT_LOCK)
        .fetch_one(conn)
        .await
}

pub(crate) async fn recover_interrupted(conn: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE dataset_import_runs AS r
         SET status = 'failed', finished_at = clock_timestamp(), failure_code = 'worker_interrupted',
             report = jsonb_build_object(
                 'status', 'failed', 'version', r.requested_version_key,
                 'base_version', (SELECT version_key FROM dataset_versions WHERE id = r.base_dataset_version_id),
                 'sha256', encode(r.input_sha256, 'hex'),
                 'error', jsonb_build_object('code', 'worker_interrupted', 'message', 'previous importer session ended before completion'))
         WHERE r.status = 'running'",
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub(crate) async fn start(
    conn: &mut PgConnection,
    version: &str,
    base: Option<i64>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO dataset_import_runs (requested_version_key, base_dataset_version_id, status)
         VALUES ($1, $2, 'running') RETURNING id",
    )
    .bind(version)
    .bind(base)
    .fetch_one(conn)
    .await
}

pub(crate) async fn record_hash(
    conn: &mut PgConnection,
    run: i64,
    sha256: &[u8; 32],
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE dataset_import_runs SET input_sha256 = $2 WHERE id = $1")
        .bind(run)
        .bind(sha256.as_slice())
        .execute(conn)
        .await?;
    Ok(())
}

pub(crate) async fn finish_failed(
    conn: &mut PgConnection,
    run: i64,
    report: &ImportReport,
    code: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE dataset_import_runs SET status = 'failed', finished_at = clock_timestamp(),
             failure_code = $2, report = $3 WHERE id = $1 AND status = 'running'",
    )
    .bind(run)
    .bind(code)
    .bind(Json(report))
    .execute(conn)
    .await?;
    Ok(())
}

pub(crate) async fn finish_success(
    conn: &mut PgConnection,
    run: i64,
    version: i64,
    report: &ImportReport,
) -> Result<(), DatasetError> {
    let result = sqlx::query(
        "UPDATE dataset_import_runs SET status = $3, finished_at = clock_timestamp(), dataset_version_id = $2,
             added_count = $4, changed_count = $5, absent_count = $6, unchanged_count = $7, report = $8
         WHERE id = $1 AND status = 'running'",
    )
    .bind(run)
    .bind(version)
    .bind(report.status)
    .bind(report.counts.added)
    .bind(report.counts.changed)
    .bind(report.counts.absent)
    .bind(report.counts.unchanged)
    .bind(Json(report))
    .execute(conn)
    .await?;
    if result.rows_affected() != 1 {
        return Err(DatasetError::new(
            "integrity_check_failed",
            "running import audit row is missing",
        ));
    }
    Ok(())
}

pub(crate) async fn activate(conn: &mut PgConnection, version: i64) -> Result<(), DatasetError> {
    let result =
        sqlx::query("UPDATE dataset_state SET active_dataset_version_id = $1 WHERE singleton")
            .bind(version)
            .execute(conn)
            .await?;
    if result.rows_affected() != 1 {
        return Err(DatasetError::new(
            "integrity_check_failed",
            "active dataset singleton is missing",
        ));
    }
    Ok(())
}
