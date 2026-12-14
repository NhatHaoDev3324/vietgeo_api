use sqlx::{Postgres, Transaction};

use super::Result;

pub(super) async fn check_ward_counts(tx: &mut Transaction<'_, Postgres>) -> Result<()> {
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
