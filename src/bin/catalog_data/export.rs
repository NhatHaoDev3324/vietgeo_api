use std::{
    fs::{self, File},
    io::{BufWriter, ErrorKind, Write},
    path::Path,
};

use serde_json::value::RawValue;
use sqlx::{Connection, Postgres, Transaction, types::Json};
use vietgeo_api::{config::DatabaseConfig, database::connect_session};

use super::{Result, V1_FILES, validation::check_ward_counts};

type JsonRow = Json<Box<RawValue>>;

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

pub(super) async fn run(root: &Path) -> Result<()> {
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
