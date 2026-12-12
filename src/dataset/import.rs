use super::{
    diff,
    input::{PROVINCES, WARDS, load_dataset},
    models::*,
};
use crate::{
    config::Env,
    database::{connect_session, repositories as repo},
};
use sqlx::{Connection, PgConnection};
use std::collections::HashMap;

pub async fn plan(options: &ImportOptions) -> ImportReport {
    let mut report = ImportReport::new(options);
    if let Err(error) = preview(options, &mut report).await {
        report.fail(error);
    }
    report
}

pub async fn apply(options: &ImportOptions, expected: &ApplyExpectations) -> ImportReport {
    let mut report = ImportReport::new(options);
    match session().await {
        Ok(mut conn) => {
            if let Err(error) = apply_locked(&mut conn, options, expected, &mut report).await {
                report.fail(error);
            }
            // The advisory lock belongs to this session, never a pooled connection.
            let _ = conn.close().await;
        }
        Err(error) => report.fail(error),
    }
    report
}

async fn apply_locked(
    conn: &mut PgConnection,
    options: &ImportOptions,
    expected: &ApplyExpectations,
    report: &mut ImportReport,
) -> Result<(), DatasetError> {
    if !repo::audit::lock(conn).await? {
        return Err(DatasetError::new(
            "import_busy",
            "another dataset import holds the advisory lock",
        ));
    }
    repo::audit::recover_interrupted(conn).await?;
    let base = repo::active(conn).await?;
    report.base_version = base.as_ref().map(|version| version.key.clone());
    let run = repo::audit::start(
        conn,
        &options.version,
        base.as_ref().map(|version| version.id),
    )
    .await?;
    if let Err(error) = apply_run(conn, options, expected, base.as_ref(), run, report).await {
        let code = error.code;
        report.fail(error);
        // If a commit was sent but not acknowledged, its result is only known after
        // the next lock holder inspects the audit row. Do not overwrite it here.
        if code != "commit_unconfirmed" && code != "rollback_unconfirmed" {
            repo::audit::finish_failed(conn, run, report, code).await?;
        }
    }
    Ok(())
}

async fn apply_run(
    conn: &mut PgConnection,
    options: &ImportOptions,
    expected: &ApplyExpectations,
    base: Option<&repo::Version>,
    run: i64,
    report: &mut ImportReport,
) -> Result<(), DatasetError> {
    let input = load_dataset(&options.data);
    let hash = match &input {
        Ok(data) => Some(&data.sha256),
        Err(error) => error.sha256.as_ref(),
    };
    if let Some(hash) = hash {
        repo::audit::record_hash(conn, run, hash).await?;
    }
    let mut input = input?;
    report.describe(&mut input, options.effective.as_ref());
    if input.sha256 != expected.sha256 {
        return Err(DatasetError::new(
            "source_changed",
            "canonical SHA-256 differs from the reviewed preview",
        ));
    }
    if let Some(id) = existing(conn, options, &input).await? {
        report.status = "skipped";
        return repo::audit::finish_success(conn, run, id, report).await;
    }
    if base.map(|version| version.key.as_str()) != expected.active.as_deref() {
        return Err(DatasetError::new(
            "stale_base",
            "active dataset differs from the reviewed preview",
        ));
    }
    check_age(base, &input)?;

    let mut tx = conn.begin().await?;
    let result = publish(&mut tx, options, base, run, report, &mut input).await;
    if let Err(error) = result {
        tx.rollback().await.map_err(|_| {
            DatasetError::new(
                "rollback_unconfirmed",
                "lost the database session while rolling back the import",
            )
        })?;
        return Err(error);
    }
    tx.commit().await.map_err(|error| {
        // SQL errors known to reject COMMIT can be finalized as ordinary failures.
        let rejected = error
            .as_database_error()
            .and_then(|error| error.code())
            .is_some_and(|state| {
                !state.starts_with("08") && !state.starts_with("57") && state != "40003"
            });
        if rejected {
            DatasetError::database(&error)
        } else {
            DatasetError::new(
                "commit_unconfirmed",
                "publication result is unconfirmed; replay the same import to reconcile",
            )
        }
    })
}

async fn publish(
    conn: &mut PgConnection,
    options: &ImportOptions,
    base: Option<&repo::Version>,
    run: i64,
    report: &mut ImportReport,
    input: &mut NormalizedDataset,
) -> Result<(), DatasetError> {
    resolve_types(conn, input).await?;
    compare(conn, base, input, report).await?;
    let version = repo::publish::insert_snapshot(conn, options, input).await?;
    repo::audit::activate(conn, version).await?;
    report.status = "succeeded";
    repo::audit::finish_success(conn, run, version, report).await
}

async fn preview(options: &ImportOptions, report: &mut ImportReport) -> Result<(), DatasetError> {
    let mut input = load_dataset(&options.data)?;
    report.describe(&mut input, options.effective.as_ref());
    let mut conn = session().await?;
    let mut tx = conn.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    let base = repo::active(&mut tx).await?;
    report.base_version = base.as_ref().map(|version| version.key.clone());
    resolve_types(&mut tx, &mut input).await?;
    if existing(&mut tx, options, &input).await?.is_none() {
        check_age(base.as_ref(), &input)?;
    }
    compare(&mut tx, base.as_ref(), &input, report).await?;
    tx.commit().await?;
    Ok(())
}

async fn session() -> Result<PgConnection, DatasetError> {
    let env = Env::load().map_err(|error| DatasetError::new("configuration_error", error))?;
    connect_session(&env.database).await.map_err(|error| {
        use crate::database::DatabaseError::*;
        DatasetError::new(
            "database_error",
            match error {
                InvalidUrl => "invalid DATABASE_URL",
                Timeout => "PostgreSQL connection timed out",
                ConnectionFailed => "PostgreSQL connection failed",
            },
        )
    })
}

async fn resolve_types(
    conn: &mut PgConnection,
    input: &mut NormalizedDataset,
) -> Result<(), DatasetError> {
    let types = repo::types(conn).await?;
    let mut registry = HashMap::<_, HashMap<_, _>>::new();
    for (level, label, key) in &types {
        registry
            .entry(*level)
            .or_default()
            .insert(label.as_str(), key.as_str());
    }
    for unit in &mut input.current {
        let level = unit.level();
        let key = registry
            .get(&level)
            .and_then(|labels| labels.get(unit.type_key.as_str()))
            .ok_or_else(|| {
                DatasetError::input(
                    if level == 1 { PROVINCES } else { WARDS },
                    Some(unit.row),
                    "type",
                    "type not registered for administrative level",
                )
            })?;
        unit.type_key.clear();
        unit.type_key.push_str(key);
    }
    Ok(())
}

async fn existing(
    conn: &mut PgConnection,
    options: &ImportOptions,
    input: &NormalizedDataset,
) -> Result<Option<i64>, DatasetError> {
    let matches = repo::existing(conn, &options.version, &input.sha256).await?;
    match matches.as_slice() {
        [] => Ok(None),
        [version]
            if version.key == options.version
                && version.sha256 == input.sha256
                && version.effective_on == options.effective.as_ref().map(|value| value.on)
                && version.effective_source_url.as_deref()
                    == options
                        .effective
                        .as_ref()
                        .map(|value| value.source.as_str()) =>
        {
            Ok(Some(version.id))
        }
        _ => Err(DatasetError::new(
            "version_conflict",
            "version key, content hash, or effective metadata conflicts with an existing snapshot",
        )),
    }
}

fn check_age(base: Option<&repo::Version>, input: &NormalizedDataset) -> Result<(), DatasetError> {
    if base.is_some_and(|base| {
        (input.law_coverage_through, input.built_on) < (base.law_coverage_through, base.built_on)
    }) {
        return Err(DatasetError::new(
            "older_snapshot",
            "source coverage and build dates precede the active snapshot",
        ));
    }
    Ok(())
}

async fn compare(
    conn: &mut PgConnection,
    base: Option<&repo::Version>,
    input: &NormalizedDataset,
    report: &mut ImportReport,
) -> Result<(), DatasetError> {
    let (units, mappings) = match base {
        Some(base) => repo::snapshot(conn, base.id).await?,
        None => (Vec::new(), Vec::new()),
    };
    (report.counts, report.unit_diffs) = diff::units(&units, &input.current);
    let claims = diff::claims(
        &mappings,
        input
            .mappings
            .iter()
            .map(|claim| claim.identity(&input.legacy)),
    );
    report.mapping_counts.added = claims.added;
    report.mapping_counts.absent = claims.absent;
    Ok(())
}
