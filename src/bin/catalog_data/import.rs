use std::{fs::File, io::BufReader, path::Path};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Number;
use sqlx::{Connection, types::Json};
use vietgeo_api::{config::DatabaseConfig, database::connect_session};

use super::{Result, V1_FILES, validation::check_child_counts};

pub(super) async fn run(dir: &Path) -> Result<()> {
    import_v1(&dir.join("v1")).await?;
    import_v2(&dir.join("v2")).await
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct HistoricalUnit {
    level: i16,
    code: String,
    name: String,
    full_name: String,
    #[serde(rename = "type")]
    unit_type: String,
    #[serde(deserialize_with = "Option::deserialize")]
    parent_code: Option<String>,
    slug: String,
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

fn check_level(file: &str, expected: i16, mut levels: impl Iterator<Item = i16>) -> Result<()> {
    if levels.any(|level| level != expected) {
        return Err(format!("{file} must contain only level {expected} units").into());
    }
    Ok(())
}

fn check_slug(file: &str, mismatch: Option<(String, String, String)>) -> Result<()> {
    if let Some((code, input, expected)) = mismatch {
        return Err(
            format!("{file}: unit {code} has slug {input:?}; expected {expected:?}").into(),
        );
    }
    Ok(())
}

async fn import_v1(dir: &Path) -> Result<()> {
    let mut levels = Vec::with_capacity(V1_FILES.len());
    for (index, file) in V1_FILES.into_iter().enumerate() {
        let rows: Vec<HistoricalUnit> = read_rows(dir, file)?;
        let level = index as i16 + 1;
        check_level(file, level, rows.iter().map(|unit| unit.level))?;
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
        let mismatch = sqlx::query_as(
            "WITH input AS (
                 SELECT * FROM jsonb_to_recordset($1) AS unit(
                     level smallint, code text, name text, full_name text, type text, parent_code text, slug text
                 )
             ), inserted AS (
                 INSERT INTO administrative_units_v1 (level, code, name, full_name, type, parent_code)
                 SELECT level, code, name, full_name, type, parent_code FROM input RETURNING code, slug
             )
             SELECT inserted.code, input.slug, inserted.slug FROM inserted JOIN input USING (code)
             WHERE inserted.slug <> input.slug ORDER BY inserted.code LIMIT 1",
        )
        .bind(Json(rows))
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| format!("{file}: {error}"))?;
        check_slug(file, mismatch)?;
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
    level: i16,
    code: String,
    name: String,
    full_name: String,
    #[serde(rename = "type")]
    unit_type: String,
    #[serde(deserialize_with = "Option::deserialize")]
    parent_code: Option<String>,
    slug: String,
    reported_child_count: i32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CurrentWard {
    level: i16,
    code: String,
    name: String,
    full_name: String,
    #[serde(rename = "type")]
    unit_type: String,
    parent_code: String,
    slug: String,
    postal_code: String,
    area_km2: Number,
    #[serde(deserialize_with = "Option::deserialize")]
    reported_population: Option<i64>,
    source_citation: String,
}

async fn import_v2(dir: &Path) -> Result<()> {
    let provinces: Vec<CurrentProvince> = read_rows(dir, "provinces.json")?;
    let wards: Vec<CurrentWard> = read_rows(dir, "wards.json")?;
    check_level("provinces.json", 1, provinces.iter().map(|unit| unit.level))?;
    check_level("wards.json", 2, wards.iter().map(|unit| unit.level))?;
    if provinces.iter().any(|unit| unit.parent_code.is_some()) {
        return Err("provinces.json: provinces cannot have a parent_code".into());
    }
    let mut conn = connect_session(&DatabaseConfig::load()?).await?;
    let mut tx = conn.begin().await?;
    sqlx::query("LOCK TABLE administrative_units_v2 IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM administrative_units_v2")
        .execute(&mut *tx)
        .await?;
    let mismatch = sqlx::query_as(
        "WITH input AS (
             SELECT * FROM jsonb_to_recordset($1) AS province(
                 level smallint, code text, name text, full_name text, type text, parent_code text, slug text,
                 reported_child_count integer
             )
         ), inserted AS (
             INSERT INTO administrative_units_v2 (level, code, name, full_name, type, parent_code)
             SELECT level, code, name, full_name, type, parent_code FROM input RETURNING id, code, slug
         ), profiles AS (
             INSERT INTO province_details_v2 (unit_id, reported_child_count)
             SELECT id, reported_child_count FROM inserted JOIN input USING (code)
         )
         SELECT inserted.code, input.slug, inserted.slug FROM inserted JOIN input USING (code)
         WHERE inserted.slug <> input.slug ORDER BY inserted.code LIMIT 1",
    )
    .bind(Json(&provinces))
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("provinces.json: {error}"))?;
    check_slug("provinces.json", mismatch)?;
    let mismatch = sqlx::query_as(
        "WITH input AS (
             SELECT * FROM jsonb_to_recordset($1) AS ward(
                 level smallint, code text, name text, full_name text, type text, parent_code text, slug text,
                 postal_code text, area_km2 numeric, reported_population bigint, source_citation text
             )
         ), new_documents AS (
             INSERT INTO legal_documents_v2 (source_citation)
             SELECT DISTINCT source_citation FROM input
             WHERE NOT EXISTS (SELECT FROM legal_documents_v2 d WHERE d.source_citation = input.source_citation)
             RETURNING id, source_citation
         ), documents AS (
             SELECT id, source_citation FROM legal_documents_v2 UNION ALL SELECT id, source_citation FROM new_documents
         ), inserted AS (
             INSERT INTO administrative_units_v2 (level, code, name, full_name, type, parent_code)
             SELECT level, code, name, full_name, type, parent_code FROM input RETURNING id, code, slug
         ), profiles AS (
             INSERT INTO ward_details_v2 (unit_id, postal_code, area_km2, reported_population, legal_document_id)
             SELECT inserted.id, postal_code, area_km2, reported_population, doc.id
             FROM inserted JOIN input USING (code) LEFT JOIN documents doc USING (source_citation)
         )
         SELECT inserted.code, input.slug, inserted.slug FROM inserted JOIN input USING (code)
         WHERE inserted.slug <> input.slug ORDER BY inserted.code LIMIT 1",
    )
    .bind(Json(&wards))
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| format!("wards.json: {error}"))?;
    check_slug("wards.json", mismatch)?;
    check_child_counts(&mut tx).await?;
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
