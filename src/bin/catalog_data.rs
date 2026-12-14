use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Number, value::RawValue};
use sqlx::{Connection, Postgres, Transaction, types::Json};
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{BufReader, BufWriter, ErrorKind, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use vietgeo_api::{config::DatabaseConfig, database::connect_session};

const V1_FILES: [&str; 3] = ["provinces.json", "districts.json", "wards.json"];
type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;
type JsonRow = Json<Box<RawValue>>;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct HistoricalUnit {
    level: i16,
    code: String,
    name: String,
    full_name: String,
    #[serde(rename = "type")]
    type_key: String,
    parent_code: Option<String>,
}

fn read_rows<T: DeserializeOwned>(dir: &Path, file: &str) -> Result<Vec<T>> {
    let path = dir.join(file);
    let input = File::open(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let rows: Vec<T> = serde_json::from_reader(BufReader::new(input))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if rows.is_empty() {
        return Err(format!("{} cannot be empty", path.display()).into());
    }
    Ok(rows)
}

async fn import_v1(dir: &Path) -> Result<()> {
    let mut levels = Vec::with_capacity(V1_FILES.len());
    for (index, file) in V1_FILES.into_iter().enumerate() {
        let rows: Vec<HistoricalUnit> = read_rows(dir, file)?;
        let level = index as i16 + 1;
        if rows.iter().any(|unit| unit.level != level) {
            return Err(format!("{file} must contain only level {level} units").into());
        }
        if level == 1 && rows.iter().any(|unit| unit.parent_code.is_some()) {
            return Err(format!("{file}: provinces cannot have a parent_code").into());
        }
        levels.push(rows);
    }

    let mut conn = connect_session(&DatabaseConfig::load()?).await?;
    let mut tx = conn.begin().await?;
    sqlx::query("LOCK TABLE administrative_units_v1 IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM administrative_units_v1")
        .execute(&mut *tx)
        .await?;
    for (file, rows) in V1_FILES.into_iter().zip(&levels) {
        sqlx::query(
            r#"INSERT INTO administrative_units_v1 (level, code, name, full_name, type_key, parent_id)
               SELECT unit.level, unit.code, unit.name, unit.full_name, unit."type", parent.id
               FROM jsonb_to_recordset($1) AS unit(
                   level smallint, code text, name text, full_name text, "type" text, parent_code text
               )
               LEFT JOIN administrative_units_v1 parent
                   ON parent.level = unit.level - 1 AND parent.code = unit.parent_code"#,
        )
        .bind(Json(rows))
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("{file}: {error}"))?;
    }
    tx.commit().await?;
    println!(
        "v1: {} provinces, {} districts, {} wards",
        levels[0].len(),
        levels[1].len(),
        levels[2].len()
    );
    Ok(())
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CurrentProvince {
    code: String,
    name: String,
    full_name: String,
    #[serde(rename = "type")]
    type_key: String,
    reported_ward_count: i32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CurrentWard {
    code: String,
    name: String,
    full_name: String,
    #[serde(rename = "type")]
    type_key: String,
    parent_code: String,
    postal_code: String,
    area_km2: Number,
    #[serde(deserialize_with = "Option::deserialize")]
    reported_population: Option<i64>,
    source_citation: String,
}

async fn import_v2(dir: &Path) -> Result<()> {
    let provinces: Vec<CurrentProvince> = read_rows(dir, "provinces.json")?;
    let wards: Vec<CurrentWard> = read_rows(dir, "wards.json")?;
    let mut conn = connect_session(&DatabaseConfig::load()?).await?;
    let mut tx = conn.begin().await?;
    sqlx::query("LOCK TABLE administrative_units_v2 IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM administrative_units_v2")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        r#"WITH input AS (
               SELECT * FROM jsonb_to_recordset($1) AS province(
                   code text, name text, full_name text, "type" text, reported_ward_count integer
               )
           ), provinces AS (
               INSERT INTO administrative_units_v2 (level, code, name, full_name, type_key)
               SELECT 1, code, name, full_name, "type" FROM input RETURNING id, code
           )
           INSERT INTO province_details_v2 (unit_id, reported_ward_count)
           SELECT id, reported_ward_count FROM provinces JOIN input USING (code)"#,
    )
    .bind(Json(&provinces))
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("provinces.json: {error}"))?;
    sqlx::query(
        r#"WITH input AS (
               SELECT * FROM jsonb_to_recordset($1) AS ward(
                   code text, name text, full_name text, "type" text, parent_code text,
                   postal_code text, area_km2 numeric, reported_population bigint, source_citation text
               )
           ), new_documents AS (
               INSERT INTO legal_documents_v2 (citation)
               SELECT DISTINCT source_citation FROM input
               WHERE NOT EXISTS (SELECT FROM legal_documents_v2 d WHERE d.citation = input.source_citation)
               RETURNING id, citation
           ), documents AS (
               SELECT id, citation FROM legal_documents_v2 UNION ALL SELECT id, citation FROM new_documents
           ), wards AS (
               INSERT INTO administrative_units_v2 (level, code, name, full_name, type_key, parent_id)
               SELECT 2, input.code, input.name, input.full_name, input."type", parent.id
               FROM input LEFT JOIN administrative_units_v2 parent ON parent.level = 1 AND parent.code = input.parent_code
               RETURNING id, code
           )
           INSERT INTO ward_details_v2 (unit_id, postal_code, area_km2, reported_population, legal_document_id)
           SELECT wards.id, postal_code, area_km2, reported_population, doc.id
           FROM wards JOIN input USING (code) LEFT JOIN documents doc ON doc.citation = input.source_citation"#,
    )
    .bind(Json(&wards))
    .execute(&mut *tx)
    .await
    .map_err(|error| format!("wards.json: {error}"))?;
    check_ward_counts(&mut tx).await?;
    sqlx::query(
        "DELETE FROM legal_documents_v2 d
         WHERE NOT EXISTS (SELECT FROM ward_details_v2 w WHERE w.legal_document_id = d.id)",
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    println!("v2: {} provinces, {} wards", provinces.len(), wards.len());
    Ok(())
}

async fn check_ward_counts(tx: &mut Transaction<'_, Postgres>) -> Result<()> {
    let mismatch: Option<(String, i32, i64)> = sqlx::query_as(
        "SELECT p.code, profile.reported_ward_count, count(w.id)
         FROM administrative_units_v2 p JOIN province_details_v2 profile ON profile.unit_id = p.id
         LEFT JOIN administrative_units_v2 w ON w.parent_id = p.id
         GROUP BY p.code, profile.reported_ward_count
         HAVING count(w.id) <> profile.reported_ward_count
         ORDER BY p.code LIMIT 1",
    )
    .fetch_optional(&mut **tx)
    .await?;
    if let Some((code, reported, actual)) = mismatch {
        return Err(
            format!("provinces.json: {code} reports {reported} wards but has {actual}").into(),
        );
    }
    Ok(())
}

async fn historical_rows(tx: &mut Transaction<'_, Postgres>, level: i16) -> Result<Vec<JsonRow>> {
    let rows = sqlx::query_scalar(
        "SELECT json_build_object('level', u.level, 'code', u.code, 'name', u.name, 'full_name', u.full_name,
                                  'type', u.type_key, 'parent_code', parent.code)
         FROM administrative_units_v1 u
         LEFT JOIN administrative_units_v1 parent ON parent.id = u.parent_id
         WHERE u.level = $1 ORDER BY u.code",
    )
    .bind(level)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows)
}

async fn current_rows(tx: &mut Transaction<'_, Postgres>) -> Result<(Vec<JsonRow>, Vec<JsonRow>)> {
    let provinces: Vec<JsonRow> = sqlx::query_scalar(
        "SELECT json_build_object(
             'code', u.code, 'name', u.name, 'full_name', u.full_name, 'type', u.type_key,
             'reported_ward_count', p.reported_ward_count)
         FROM administrative_units_v2 u JOIN province_details_v2 p ON p.unit_id = u.id
         ORDER BY u.code",
    )
    .fetch_all(&mut **tx)
    .await?;
    let wards: Vec<JsonRow> = sqlx::query_scalar(
        "SELECT json_build_object(
             'code', u.code, 'name', u.name, 'full_name', u.full_name, 'type', u.type_key,
             'parent_code', parent.code, 'postal_code', w.postal_code, 'area_km2', w.area_km2,
             'reported_population', w.reported_population, 'source_citation', doc.citation)
         FROM administrative_units_v2 u JOIN ward_details_v2 w ON w.unit_id = u.id
         JOIN administrative_units_v2 parent ON parent.id = u.parent_id
         JOIN legal_documents_v2 doc ON doc.id = w.legal_document_id
         ORDER BY u.code",
    )
    .fetch_all(&mut **tx)
    .await?;
    let units: i64 = sqlx::query_scalar("SELECT count(*) FROM administrative_units_v2")
        .fetch_one(&mut **tx)
        .await?;
    if units != (provinces.len() + wards.len()) as i64 {
        return Err("Cannot export the v2 catalog: province or ward profiles are missing".into());
    }
    Ok((provinces, wards))
}

fn write_rows(path: &Path, rows: &[JsonRow]) -> Result<()> {
    let mut out = BufWriter::new(File::create_new(path)?);
    writeln!(out, "[")?;
    for (index, row) in rows.iter().enumerate() {
        out.write_all(b"  ")?;
        serde_json::to_writer(&mut out, &row.0)?;
        if index + 1 < rows.len() {
            out.write_all(b",")?;
        }
        writeln!(out)?;
    }
    writeln!(out, "]")?;
    out.flush()?;
    out.get_ref().sync_all()?;
    Ok(())
}

fn require_new_destination(root: &Path) -> Result<()> {
    match fs::symlink_metadata(root) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => Err(format!("Export destination already exists: {}", root.display()).into()),
    }
}

fn publish_export(root: &Path, prepare: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let name = root
        .file_name()
        .ok_or("Export requires a new directory name")?;
    let parent = root
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let target = parent.canonicalize()?.join(name);
    require_new_destination(&target)?;
    let staging = tempfile::Builder::new()
        .prefix(".vietgeo-export-")
        .tempdir_in(target.parent().ok_or("Missing export parent directory")?)?;
    prepare(staging.path())?;
    require_new_destination(&target)?;
    fs::rename(staging.path(), &target)?;
    let _ = staging.keep();
    Ok(())
}

async fn export(root: &Path) -> Result<()> {
    require_new_destination(root)?;
    let mut conn = connect_session(&DatabaseConfig::load()?).await?;
    let mut tx = conn.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let v1_provinces = historical_rows(&mut tx, 1).await?;
    let v1_districts = historical_rows(&mut tx, 2).await?;
    let v1_wards = historical_rows(&mut tx, 3).await?;
    let (v2_provinces, v2_wards) = current_rows(&mut tx).await?;
    check_ward_counts(&mut tx).await?;
    tx.commit().await?;

    for (label, rows) in [
        ("v1 provinces", &v1_provinces),
        ("v1 districts", &v1_districts),
        ("v1 wards", &v1_wards),
        ("v2 provinces", &v2_provinces),
        ("v2 wards", &v2_wards),
    ] {
        if rows.is_empty() {
            return Err(format!("Cannot export empty {label} catalog").into());
        }
    }
    publish_export(root, |staging| {
        let v1 = staging.join("v1");
        let v2 = staging.join("v2");
        fs::create_dir(&v1)?;
        fs::create_dir(&v2)?;
        for (file, rows) in V1_FILES
            .into_iter()
            .zip([&v1_provinces, &v1_districts, &v1_wards])
        {
            write_rows(&v1.join(file), rows)?;
        }
        write_rows(&v2.join("provinces.json"), &v2_provinces)?;
        write_rows(&v2.join("wards.json"), &v2_wards)?;
        Ok(())
    })?;
    println!(
        "Exported v1 ({}/{}/{}) and v2 ({}/{}) to {}",
        v1_provinces.len(),
        v1_districts.len(),
        v1_wards.len(),
        v2_provinces.len(),
        v2_wards.len(),
        root.display()
    );
    Ok(())
}

async fn import_all(dir: &Path) -> Result<()> {
    import_v1(&dir.join("v1")).await?;
    import_v2(&dir.join("v2")).await
}

#[tokio::main]
async fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let action = args.next();
    let dir = args.next().filter(|arg| !arg.is_empty()).map(PathBuf::from);
    let result = match (
        action.as_deref().and_then(|arg| arg.to_str()),
        dir,
        args.next(),
    ) {
        (Some("import-all"), Some(dir), None) => import_all(&dir).await,
        (Some("export"), Some(dir), None) => export(&dir).await,
        _ => {
            eprintln!("Usage: catalog_data <import-all|export> <data-dir>");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_and_conflicting_exports_are_not_published() {
        let temp = tempfile::tempdir().unwrap();
        let destination = temp.path().join("export");
        let failed = publish_export(&destination, |staging| {
            fs::write(staging.join("partial.json"), b"[]")?;
            assert!(!destination.exists());
            Err(std::io::Error::other("injected I/O error").into())
        });
        assert!(failed.is_err());
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);

        let conflict = publish_export(&destination, |staging| {
            fs::write(staging.join("other.json"), b"[]")?;
            fs::create_dir(&destination)?;
            fs::write(destination.join("existing.json"), b"[1]")?;
            Ok(())
        });
        assert!(conflict.is_err());
        assert_eq!(fs::read(destination.join("existing.json")).unwrap(), b"[1]");
        assert!(!destination.join("other.json").exists());
    }
}
