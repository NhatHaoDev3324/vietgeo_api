use sqlx::{Postgres, Transaction};

use super::{Result, dataset::PROVINCES};

pub(super) async fn check_child_counts(tx: &mut Transaction<'_, Postgres>) -> Result<()> {
    let mismatch: Option<(String, i32, i64)> = sqlx::query_as(
        "SELECT p.code, profile.reported_child_count, count(w.code)
         FROM administrative_units_v2 p JOIN province_details_v2 profile ON profile.unit_id = p.id
         LEFT JOIN administrative_units_v2 w ON (w.parent_level, w.parent_code) = (p.level, p.code)
         GROUP BY p.code, profile.reported_child_count
         HAVING count(w.code) <> profile.reported_child_count
         ORDER BY p.code LIMIT 1",
    )
    .fetch_optional(&mut **tx)
    .await?;
    if let Some((code, reported, actual)) = mismatch {
        return Err(
            format!("{PROVINCES}: {code} reports {reported} child units but has {actual}").into(),
        );
    }
    Ok(())
}
