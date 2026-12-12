use crate::{
    api::{
        ApiState,
        query::{Page, PageRequest, Search, parse_search, validate_code, validation},
        snapshot::{SnapshotData, resolve},
    },
    cache::Lifetime,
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
    state: &ApiState,
    query: &LegacyQuery,
) -> Result<SnapshotData<Page<LegacyUnit>>, ApiError> {
    let code = code(query.code.as_deref(), "code")?;
    let search = parse_search(query.q.as_deref())?;
    let page = PageRequest::new(query.limit, query.offset)?;
    let snapshot = resolve(state, query.dataset_version.as_deref()).await?;
    let key = (page.offset() <= 200 && !matches!(search, Some(Search::Name(_)))).then(|| {
        let lifetime = if code.is_some() || search.is_some() {
            Lifetime::Lookup
        } else {
            Lifetime::List
        };
        snapshot.cache_key("legacy", (code, &search, page), lifetime)
    });
    let data = state
        .cache
        .load(key, async {
            let rows =
                repository::legacy(&state.pool, snapshot.id, code, search.as_ref(), page).await?;
            Ok::<_, ApiError>(page.finish(rows))
        })
        .await?;
    Ok(snapshot.attach(data))
}

pub(super) async fn mappings(
    state: &ApiState,
    query: &MappingQuery,
) -> Result<SnapshotData<Page<Mapping>>, ApiError> {
    let from = code(query.from_code.as_deref(), "from_code")?;
    let to = code(query.to_code.as_deref(), "to_code")?;
    if from.is_none() && to.is_none() {
        return Err(validation("from_code", "Provide from_code or to_code"));
    }
    let page = PageRequest::new(query.limit, query.offset)?;
    let snapshot = resolve(state, query.dataset_version.as_deref()).await?;
    let key = (page.offset() <= 200)
        .then(|| snapshot.cache_key("mappings", (from, to, page), Lifetime::Lookup));
    let data = state
        .cache
        .load(key, async {
            let rows = repository::mappings(&state.pool, snapshot.id, from, to, page).await?;
            Ok::<_, ApiError>(page.finish(rows))
        })
        .await?;
    Ok(snapshot.attach(data))
}
