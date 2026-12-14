use sqlx::PgPool;

pub(super) async fn catalogs_ready(pool: &PgPool) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM administrative_units_v2 WHERE level = 2)
            AND EXISTS (SELECT 1 FROM public.administrative_units_v1 WHERE level = 3)",
    )
    .fetch_one(pool)
    .await
}
