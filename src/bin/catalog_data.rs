use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use sqlx::{Connection, Postgres, Transaction, types::Json};
use std::{
    env,
    error::Error,
    fs::{self, File},
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use vietgeo_api::{config::ENV, database::connect_session};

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

async fn import_v1(dir: &Path) -> Result<()> {
    let mut levels = Vec::with_capacity(V1_FILES.len());
    for (index, file) in V1_FILES.into_iter().enumerate() {
        let path = dir.join(file);
        let input = File::open(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let rows: Vec<HistoricalUnit> = serde_json::from_reader(BufReader::new(input))
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let level = index as i16 + 1;
        if rows.is_empty() || rows.iter().any(|unit| unit.level != level) {
            return Err(format!(
                "{file} must contain only level {level} units and cannot be empty"
            )
            .into());
        }
        levels.push(rows);
    }

    let mut conn = connect_session(&ENV.database).await?;
    let mut tx = conn.begin().await?;
    // Serialize refreshes. Readers continue seeing the old committed catalog until commit.
    sqlx::query("LOCK TABLE pre_merge_units IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM pre_merge_units")
        .execute(&mut *tx)
        .await?;
    for (file, rows) in V1_FILES.into_iter().zip(&levels) {
        sqlx::query(
            r#"INSERT INTO pre_merge_units (level, code, name, full_name, type_key, parent_code)
               SELECT level, code, name, full_name, "type", parent_code
               FROM jsonb_to_recordset($1) AS unit(
                   level smallint, code text, name text, full_name text, "type" text, parent_code text
               )"#,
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

#[derive(Serialize)]
struct Manifest {
    dataset_version: String,
    built_on: String,
    law_coverage_through: String,
    counts: Counts,
}

#[derive(Serialize)]
struct Counts {
    provinces: usize,
    wards: usize,
}

async fn historical_rows(tx: &mut Transaction<'_, Postgres>, level: i16) -> Result<Vec<JsonRow>> {
    let rows = sqlx::query_scalar(
        "SELECT json_build_object('level', level, 'code', code, 'name', name, 'full_name', full_name,
                                  'type', type_key, 'parent_code', parent_code)
         FROM pre_merge_units WHERE level = $1 ORDER BY code",
    )
    .bind(level)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows)
}

async fn current_rows(
    tx: &mut Transaction<'_, Postgres>,
    id: i64,
    level: i16,
) -> Result<Vec<JsonRow>> {
    let rows = sqlx::query_scalar(
        "SELECT json_build_object(
             'level', u.level, 'code', u.code, 'name', u.name, 'full_name', u.full_name,
             'type', u.type_key, 'parent_code', parent.code,
             'profile', CASE WHEN u.level = 1 THEN json_build_object('reported_ward_count', p.reported_ward_count)
                 ELSE json_build_object('postal_code', w.postal_code, 'area_km2', w.area_km2::text,
                     'reported_population', w.reported_population, 'source_citation', doc.citation) END)
         FROM administrative_units u
         LEFT JOIN administrative_units parent ON parent.id = u.parent_id
         LEFT JOIN province_profiles p ON p.unit_id = u.id
         LEFT JOIN ward_profiles w ON w.unit_id = u.id
         LEFT JOIN legal_documents doc ON doc.id = w.legal_document_id
         WHERE u.dataset_version_id = $1 AND u.level = $2 ORDER BY u.code",
    )
    .bind(id)
    .bind(level)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows)
}

fn write_atomic(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<&mut File>) -> Result<()>,
) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().expect("output directory"))?;
    {
        let mut writer = BufWriter::new(file.as_file_mut());
        write(&mut writer)?;
        writer.flush()?;
    }
    file.persist(path)?;
    Ok(())
}

fn write_rows(path: &Path, rows: &[JsonRow]) -> Result<()> {
    write_atomic(path, |out| {
        writeln!(out, "[")?;
        for (index, row) in rows.iter().enumerate() {
            out.write_all(b"  ")?;
            serde_json::to_writer(&mut *out, &row.0)?;
            if index + 1 < rows.len() {
                out.write_all(b",")?;
            }
            writeln!(out)?;
        }
        writeln!(out, "]")?;
        Ok(())
    })
}

async fn export(root: &Path) -> Result<()> {
    let mut conn = connect_session(&ENV.database).await?;
    let mut tx = conn.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let (id, dataset_version, built_on, law_coverage_through): (i64, String, String, String) =
        sqlx::query_as(
            "SELECT v.id, v.version_key, to_char(v.built_on, 'YYYY-MM-DD'),
                    to_char(v.law_coverage_through, 'YYYY-MM-DD')
             FROM dataset_state s JOIN dataset_versions v ON v.id = s.active_dataset_version_id
             WHERE s.singleton",
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or("No v2 snapshot is active")?;
    let v1_provinces = historical_rows(&mut tx, 1).await?;
    let v1_districts = historical_rows(&mut tx, 2).await?;
    let v1_wards = historical_rows(&mut tx, 3).await?;
    let v2_provinces = current_rows(&mut tx, id, 1).await?;
    let v2_wards = current_rows(&mut tx, id, 2).await?;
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
    let v1 = root.join("v1");
    let v2 = root.join("v2");
    fs::create_dir_all(&v1)?;
    fs::create_dir_all(&v2)?;
    for (file, rows) in V1_FILES
        .into_iter()
        .zip([&v1_provinces, &v1_districts, &v1_wards])
    {
        write_rows(&v1.join(file), rows)?;
    }
    write_rows(&v2.join("provinces.json"), &v2_provinces)?;
    write_rows(&v2.join("wards.json"), &v2_wards)?;
    let manifest = Manifest {
        dataset_version,
        built_on,
        law_coverage_through,
        counts: Counts {
            provinces: v2_provinces.len(),
            wards: v2_wards.len(),
        },
    };
    write_atomic(&v2.join("manifest.json"), |out| {
        serde_json::to_writer_pretty(&mut *out, &manifest)?;
        writeln!(out)?;
        Ok(())
    })?;
    println!(
        "Exported v1 ({}/{}/{}) and v2 {} ({}/{}) to {}",
        v1_provinces.len(),
        v1_districts.len(),
        v1_wards.len(),
        manifest.dataset_version,
        manifest.counts.provinces,
        manifest.counts.wards,
        root.display()
    );
    Ok(())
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
        (Some("import-v1"), Some(dir), None) => import_v1(&dir).await,
        (Some("export"), Some(dir), None) => export(&dir).await,
        _ => {
            eprintln!("Usage: catalog_data import-v1 <v1-data-dir> | export <data-dir>");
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
