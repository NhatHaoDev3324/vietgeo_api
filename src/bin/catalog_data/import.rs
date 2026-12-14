use std::{fs::File, io::BufReader, path::Path};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Number;
use sqlx::{Connection, types::Json};
use vietgeo_api::{config::DatabaseConfig, database::connect_session};

use super::{Result, V1_FILES, validation::check_ward_counts};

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
