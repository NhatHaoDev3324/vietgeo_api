use sqlx::PgPool;

use crate::{
    api::{
        query::{Page, PageRequest, parse_search, validate_code, validation},
        snapshot::{SnapshotData, resolve},
    },
    response::ApiError,
};

use super::{
    dto::{LegacyQuery, LegacyUnit, Mapping, MappingQuery},
    repository,
};

fn code<'a>(
    value: Option<&'a str>,
    field: &'static str,
) -> Result<Option<(i16, &'a str)>, ApiError> {
    value
        .map(|code| validate_code(code, field).map(|level| (level, code)))
        .transpose()
}

pub(super) async fn legacy(
    pool: &PgPool,
    query: &LegacyQuery,
) -> Result<SnapshotData<Page<LegacyUnit>>, ApiError> {
    let code = code(query.code.as_deref(), "code")?;
    let search = parse_search(query.q.as_deref())?;
    let page = PageRequest::new(query.limit, query.offset)?;
    let snapshot = resolve(pool, query.dataset_version.as_deref()).await?;
    let rows = repository::legacy(pool, snapshot.id, code, search.as_ref(), page).await?;
    Ok(snapshot.attach(page.finish(rows)))
}

pub(super) async fn mappings(
    pool: &PgPool,
    query: &MappingQuery,
) -> Result<SnapshotData<Page<Mapping>>, ApiError> {
    let from = code(query.from_code.as_deref(), "from_code")?;
    let to = code(query.to_code.as_deref(), "to_code")?;
    if from.is_none() && to.is_none() {
        return Err(validation("from_code", "Provide from_code or to_code"));
    }
    let page = PageRequest::new(query.limit, query.offset)?;
    let snapshot = resolve(pool, query.dataset_version.as_deref()).await?;
    let rows = repository::mappings(pool, snapshot.id, from, to, page).await?;
    Ok(snapshot.attach(page.finish(rows)))
}
