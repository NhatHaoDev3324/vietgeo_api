use sqlx::{PgPool, QueryBuilder, Row, types::Json};

use crate::modules::catalog::{model::Locale, repository::unit_fields};

use super::model::{Address, Direction};

pub(super) struct Lookup {
    pub catalogs_loaded: bool,
    pub province_exists: bool,
    pub district_exists: bool,
    pub district_in_province: Option<bool>,
    /// Validated in service for 404/ownership checks; not returned to gateway.
    pub source: Option<Address>,
    pub source_province: Option<String>,
    pub source_district: Option<String>,
    pub incomplete: bool,
    pub targets: Vec<Address>,
}

pub(super) async fn lookup(
    pool: &PgPool,
    direction: Direction,
    source: &str,
    province: &str,
    district: Option<&str>,
    locale: Locale,
) -> Result<Lookup, sqlx::Error> {
    let mut query = QueryBuilder::new(
        "WITH input(catalog, code, province, district) AS NOT MATERIALIZED (SELECT ",
    );
    query
        .push_bind(direction.source_catalog())
        .push("::smallint, ")
        .push_bind(source)
        .push("::text, ")
        .push_bind(province)
        .push("::text, ")
        .push_bind(district)
        .push("::text), units AS NOT MATERIALIZED (")
        .push("SELECT 1::smallint AS catalog, level, code, name, name_en, full_name, type, parent_code, slug FROM public.administrative_units_v1 ")
        .push("UNION ALL SELECT 2::smallint, level, code, name, name_en, full_name, type, parent_code, slug FROM public.administrative_units_v2")
        .push("), display AS NOT MATERIALIZED (SELECT u.catalog, u.level, u.code, u.full_name, u.parent_code, jsonb_build_object(");
    let mut fields = query.separated(", ");
    for (name, expr) in unit_fields(locale) {
        fields
            .push("'")
            .push_unseparated(name)
            .push_unseparated("', ")
            .push_unseparated(expr);
    }
    query
        .push(") AS unit FROM units u JOIN public.unit_types t ON t.key = u.type), ")
        .push(include_str!("lookup_addresses.sql"));
    let row = query.build().fetch_one(pool).await?;
    Ok(Lookup {
        catalogs_loaded: row.try_get("catalogs_loaded")?,
        province_exists: row.try_get("province_exists")?,
        district_exists: row.try_get("district_exists")?,
        district_in_province: row.try_get("district_in_province")?,
        source: row
            .try_get::<Option<Json<Address>>, _>("source_address")?
            .map(|value| value.0),
        source_province: row.try_get("source_province")?,
        source_district: row.try_get("source_district")?,
        incomplete: row.try_get("incomplete")?,
        targets: row.try_get::<Json<_>, _>("targets")?.0,
    })
}
