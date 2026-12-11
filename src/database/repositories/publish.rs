use crate::dataset::models::{
    ATTRIBUTION, CurrentUnit, DatasetError, ImportOptions, LegacyKey, NormalizedDataset, Origin,
    Profile, SOURCE_REPOSITORY,
};
use chrono::NaiveDate;
use sqlx::{PgConnection, Postgres, QueryBuilder};
use std::collections::{HashMap, HashSet};

const BATCH: usize = 500;
type UnitIds = HashMap<String, i64>;

pub(crate) async fn insert_snapshot(
    conn: &mut PgConnection,
    options: &ImportOptions,
    input: &NormalizedDataset,
) -> Result<i64, DatasetError> {
    let id = sqlx::query_scalar(
        "INSERT INTO dataset_versions (version_key, format_version, source_repository_url,
            source_url, license, attribution, built_on, law_coverage_through, effective_on,
            effective_source_url, content_sha256)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING id",
    )
    .bind(&options.version)
    .bind(&input.format_version)
    .bind(SOURCE_REPOSITORY)
    .bind(&input.source_url)
    .bind(&input.license)
    .bind(ATTRIBUTION)
    .bind(input.built_on)
    .bind(input.law_coverage_through)
    .bind(options.effective.as_ref().map(|effective| effective.on))
    .bind(
        options
            .effective
            .as_ref()
            .map(|effective| effective.source.as_str()),
    )
    .bind(input.sha256.as_slice())
    .fetch_one(&mut *conn)
    .await?;

    let mut files = QueryBuilder::<Postgres>::new(
        "INSERT INTO dataset_files (dataset_version_id, relative_path, byte_count, row_count, sha256) ",
    );
    files.push_values(&input.files, |mut row, file| {
        row.push_bind(id)
            .push_bind(file.path)
            .push_bind(file.bytes)
            .push_bind(file.rows)
            .push_bind(file.sha256.as_slice());
    });
    files.build().execute(&mut *conn).await?;

    // The canonical loader appends wards only after all provinces.
    let (provinces, wards) = input
        .current
        .split_at(input.current.partition_point(|unit| unit.level() == 1));
    let province_ids = insert_provinces(conn, id, provinces).await?;
    let ward_ids = insert_wards(conn, id, wards, &province_ids).await?;
    let legacy_ids = insert_legacy(conn, id, input).await?;
    insert_mappings(conn, id, input, &legacy_ids, &ward_ids).await?;
    verify(conn, id, input, provinces, wards.len()).await?;
    Ok(id)
}

fn integrity(message: &'static str) -> DatasetError {
    DatasetError::new("integrity_check_failed", message)
}

async fn insert_provinces(
    conn: &mut PgConnection,
    id: i64,
    provinces: &[CurrentUnit],
) -> Result<UnitIds, DatasetError> {
    let mut ids = HashMap::with_capacity(provinces.len());
    for batch in provinces.chunks(BATCH) {
        let mut units = QueryBuilder::<Postgres>::new(
            "INSERT INTO administrative_units (dataset_version_id, catalog, level, code, name, full_name, type_key, source_url) ",
        );
        units
            .push_values(batch, |mut row, unit| {
                row.push_bind(id)
                    .push("'current', 1")
                    .push_bind(&unit.code)
                    .push_bind(&unit.name)
                    .push_bind(unit.full_name.as_deref())
                    .push_bind(&unit.type_key)
                    .push_bind(&unit.url);
            })
            .push(" RETURNING code, id");
        ids.extend(
            units
                .build_query_as::<(String, i64)>()
                .fetch_all(&mut *conn)
                .await?,
        );
        if batch.iter().any(|unit| !ids.contains_key(&unit.code)) {
            return Err(integrity(
                "inserted province codes differ from the snapshot",
            ));
        }

        let mut profiles = QueryBuilder::<Postgres>::new(
            "INSERT INTO province_profiles (dataset_version_id, unit_id, reported_ward_count) ",
        );
        profiles.push_values(batch, |mut row, unit| {
            let Profile::Province { ward_count } = unit.profile else {
                unreachable!()
            };
            row.push_bind(id)
                .push_bind(ids[&unit.code])
                .push_bind(ward_count);
        });
        profiles.build().execute(&mut *conn).await?;
    }
    Ok(ids)
}

async fn citation_ids(
    conn: &mut PgConnection,
    wards: &[CurrentUnit],
) -> Result<HashMap<String, i64>, DatasetError> {
    let citations: Vec<_> = wards
        .iter()
        .map(|unit| {
            let Profile::Ward { citation, .. } = &unit.profile else {
                unreachable!()
            };
            citation.as_str()
        })
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let mut ids = HashMap::with_capacity(citations.len());
    for batch in citations.chunks(BATCH) {
        let mut query = QueryBuilder::<Postgres>::new("INSERT INTO legal_documents (citation) ");
        query
            .push_values(batch, |mut row, &citation| {
                row.push_bind(citation);
            })
            .push(" ON CONFLICT (citation) DO NOTHING");
        query.build().execute(&mut *conn).await?;
        ids.extend(
            sqlx::query_as::<_, (String, i64)>(
                "SELECT citation, id FROM legal_documents WHERE citation = ANY($1)",
            )
            .bind(batch)
            .fetch_all(&mut *conn)
            .await?,
        );
    }
    if ids.len() != citations.len() {
        return Err(integrity(
            "one or more referenced citations were not stored",
        ));
    }
    Ok(ids)
}

async fn insert_wards(
    conn: &mut PgConnection,
    id: i64,
    wards: &[CurrentUnit],
    provinces: &UnitIds,
) -> Result<UnitIds, DatasetError> {
    let documents = citation_ids(conn, wards).await?;
    let mut ids = HashMap::with_capacity(wards.len());
    for batch in wards.chunks(BATCH) {
        let mut units = QueryBuilder::<Postgres>::new(
            "INSERT INTO administrative_units (dataset_version_id, catalog, level, code, name, type_key, source_url, parent_id) ",
        );
        units
            .push_values(batch, |mut row, unit| {
                let Profile::Ward { parent_code, .. } = &unit.profile else {
                    unreachable!()
                };
                row.push_bind(id)
                    .push("'current', 2")
                    .push_bind(&unit.code)
                    .push_bind(&unit.name)
                    .push_bind(&unit.type_key)
                    .push_bind(&unit.url)
                    .push_bind(provinces[parent_code]);
            })
            .push(" RETURNING code, id");
        ids.extend(
            units
                .build_query_as::<(String, i64)>()
                .fetch_all(&mut *conn)
                .await?,
        );
        if batch.iter().any(|unit| !ids.contains_key(&unit.code)) {
            return Err(integrity("inserted ward codes differ from the snapshot"));
        }

        let mut profiles = QueryBuilder::<Postgres>::new(
            "INSERT INTO ward_profiles (dataset_version_id, unit_id, postal_code, area_km2, reported_population, legal_document_id) ",
        );
        profiles.push_values(batch, |mut row, unit| {
            let Profile::Ward {
                postal_code,
                area,
                population,
                citation,
                ..
            } = &unit.profile
            else {
                unreachable!()
            };
            row.push_bind(id)
                .push_bind(ids[&unit.code])
                .push_bind(postal_code);
            // SQLx 0.8.6's NUMERIC encoder uses a signed i16 digit-group count.
            // Denser values within PostgreSQL's range can use its exact text input.
            if area.digits() <= 131_064 {
                row.push_bind(area);
            } else {
                row.push_bind(area.to_plain_string())
                    .push_unseparated("::text::numeric");
            }
            row.push_bind(*population).push_bind(documents[citation]);
        });
        profiles.build().execute(&mut *conn).await?;
    }
    Ok(ids)
}

async fn insert_legacy(
    conn: &mut PgConnection,
    id: i64,
    input: &NormalizedDataset,
) -> Result<HashMap<LegacyKey, i64>, DatasetError> {
    let mut ids = HashMap::with_capacity(input.legacy.len());
    let mut entries = input.legacy.iter().peekable();
    while entries.peek().is_some() {
        let mut units = QueryBuilder::<Postgres>::new(
            "INSERT INTO administrative_units (dataset_version_id, catalog, level, code, name,
                old_district_name, old_province_name, old_catalog_name, source_until_on) ",
        );
        units
            .push_values(entries.by_ref().take(BATCH), |mut row, (key, labels)| {
                row.push_bind(id)
                    .push("'legacy', 2")
                    .push_bind(&key.code)
                    .push_bind(&labels.name)
                    .push_bind(labels.district.as_deref())
                    .push_bind(labels.province.as_deref())
                    .push_bind(labels.alias.as_deref())
                    .push_bind(key.until);
            })
            .push(" RETURNING code, source_until_on, id");
        let returned = units
            .build_query_as::<(String, Option<NaiveDate>, i64)>()
            .fetch_all(&mut *conn)
            .await?;
        ids.extend(
            returned
                .into_iter()
                .map(|(code, until, id)| (LegacyKey { code, until }, id)),
        );
    }
    if input.legacy.keys().any(|key| !ids.contains_key(key)) {
        return Err(integrity(
            "inserted legacy codes or date hints differ from the snapshot",
        ));
    }
    Ok(ids)
}

async fn insert_mappings(
    conn: &mut PgConnection,
    id: i64,
    input: &NormalizedDataset,
    legacy: &HashMap<LegacyKey, i64>,
    wards: &UnitIds,
) -> Result<(), DatasetError> {
    for batch in input.mappings.chunks(BATCH) {
        let mut mappings = QueryBuilder::<Postgres>::new(
            "INSERT INTO administrative_mappings (dataset_version_id, source_row_number, level, from_unit_id,
                to_unit_id, scope_text, source_until_on, unresolved_name, unresolved_district_name,
                unresolved_province_name, unresolved_catalog_name) ",
        );
        mappings.push_values(batch, |mut row, claim| {
            let (from, labels) = match &claim.origin {
                Origin::Resolved(key) => (Some(legacy[key]), None),
                Origin::Unresolved(labels) => (None, Some(labels)),
            };
            row.push_bind(id)
                .push_bind(claim.row)
                .push_bind(claim.level)
                .push_bind(from)
                .push_bind(wards[&claim.to_code])
                .push_bind(&claim.scope)
                .push_bind(claim.until)
                .push_bind(labels.map(|labels| labels.name.as_str()))
                .push_bind(labels.and_then(|labels| labels.district.as_deref()))
                .push_bind(labels.and_then(|labels| labels.province.as_deref()))
                .push_bind(labels.and_then(|labels| labels.alias.as_deref()));
        });
        mappings.build().execute(&mut *conn).await?;
    }
    Ok(())
}

async fn verify(
    conn: &mut PgConnection,
    id: i64,
    input: &NormalizedDataset,
    provinces: &[CurrentUnit],
    wards: usize,
) -> Result<(), DatasetError> {
    let actual: (i64, i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT
            (SELECT count(*) FROM administrative_units WHERE dataset_version_id = $1 AND catalog = 'current' AND level = 1),
            (SELECT count(*) FROM administrative_units WHERE dataset_version_id = $1 AND catalog = 'current' AND level = 2),
            (SELECT count(*) FROM administrative_units WHERE dataset_version_id = $1 AND catalog = 'legacy' AND level = 2),
            (SELECT count(*) FROM administrative_units WHERE dataset_version_id = $1 AND catalog = 'legacy' AND level = 1),
            (SELECT count(*) FROM province_profiles WHERE dataset_version_id = $1),
            (SELECT count(*) FROM ward_profiles WHERE dataset_version_id = $1),
            (SELECT count(*) FROM administrative_mappings WHERE dataset_version_id = $1),
            (SELECT count(*) FROM administrative_mappings WHERE dataset_version_id = $1 AND from_unit_id IS NULL),
            (SELECT count(*) FROM administrative_mappings m LEFT JOIN administrative_units target
                ON target.id = m.to_unit_id AND target.dataset_version_id = m.dataset_version_id
                    AND target.catalog = 'current' AND target.level = m.level
             WHERE m.dataset_version_id = $1 AND target.id IS NULL)",
    ).bind(id).fetch_one(&mut *conn).await?;
    let unresolved = input
        .mappings
        .iter()
        .filter(|claim| matches!(claim.origin, Origin::Unresolved(_)))
        .count();
    let expected = (
        provinces.len() as i64,
        wards as i64,
        input.legacy.len() as i64,
        0,
        provinces.len() as i64,
        wards as i64,
        input.mappings.len() as i64,
        unresolved as i64,
        0,
    );
    if actual != expected {
        return Err(integrity(
            "stored unit, profile or claim totals differ from the snapshot",
        ));
    }

    let stored: HashMap<String, (i32, i64)> = sqlx::query_as::<_, (String, i32, i64)>(
        "SELECT province.code, p.reported_ward_count, count(ward.id)
         FROM province_profiles p
         JOIN administrative_units province ON province.id = p.unit_id
         LEFT JOIN administrative_units ward ON ward.dataset_version_id = p.dataset_version_id
             AND ward.parent_id = p.unit_id AND ward.catalog = 'current' AND ward.level = 2
         WHERE p.dataset_version_id = $1
         GROUP BY province.code, p.reported_ward_count",
    )
    .bind(id)
    .fetch_all(conn)
    .await?
    .into_iter()
    .map(|(code, reported, counted)| (code, (reported, counted)))
    .collect();
    for province in provinces {
        let Profile::Province { ward_count } = province.profile else {
            unreachable!()
        };
        if stored.get(&province.code) != Some(&(ward_count, i64::from(ward_count))) {
            return Err(integrity(
                "stored province ward total differs from the snapshot",
            ));
        }
    }
    Ok(())
}
