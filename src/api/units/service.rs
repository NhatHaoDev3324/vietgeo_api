use sqlx::PgPool;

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
    dto::{
        ChildrenQuery, Detail, DivisionTree, ListQuery, ProvinceBranch, Unit, UnitList,
        UnpaginatedListQuery,
    },
    model::{Filter, Sort},
    repository,
};

fn sort(value: Option<&str>) -> Result<Sort, ApiError> {
    match value {
        None | Some("code") => Ok(Sort::Code),
        Some("name") => Ok(Sort::Name),
        _ => Err(validation("sort", "Use code or name")),
    }
}

async fn check_type(pool: &PgPool, key: Option<&str>) -> Result<(), ApiError> {
    if let Some(key) = key
        && (key.is_empty()
            || key.len() > 96
            || key.chars().any(char::is_control)
            || !repository::has_type(pool, key).await?)
    {
        return Err(validation(
            "type",
            "Use a type key from the administrative catalog",
        ));
    }
    Ok(())
}

// Bound cache admission. Name substrings and deep pages have high cardinality
// and little reuse; leave them to PostgreSQL instead of displacing the catalog.
fn lifetime(filter: &Filter<'_>, page: PageRequest) -> Option<Lifetime> {
    if page.offset() > 200 {
        return None;
    }
    match filter.search {
        Some(Search::Name(_)) => None,
        Some(Search::Code(_)) => Some(Lifetime::Lookup),
        None if filter.level == Some(1) => Some(Lifetime::Unit),
        None => Some(Lifetime::List),
    }
}

pub(super) async fn tree(
    state: &ApiState,
    version: Option<&str>,
) -> Result<SnapshotData<DivisionTree>, ApiError> {
    let snapshot = resolve(state, version).await?;
    let mut provinces: Vec<ProvinceBranch> = Vec::new();
    for unit in repository::tree_rows(&state.pool, snapshot.id).await? {
        if unit.level == 1 {
            provinces.push(ProvinceBranch {
                unit,
                wards: Vec::new(),
            });
        } else {
            // The composite parent FK and query order put each ward after its province.
            let province = provinces.last_mut().expect("province precedes its wards");
            province.wards.push(unit);
        }
    }
    Ok(snapshot.attach(DivisionTree { provinces }))
}

fn parent_code(code: Option<&str>) -> Result<Option<&str>, ApiError> {
    if let Some(code) = code
        && validate_code(code, "parent_code")? != 1
    {
        return Err(validation("parent_code", "Use a 2-digit province code"));
    }
    Ok(code)
}

pub(super) async fn list_at_level(
    state: &ApiState,
    query: &UnpaginatedListQuery,
    level: i16,
) -> Result<SnapshotData<UnitList>, ApiError> {
    if query.level.is_some_and(|value| value != level) {
        return Err(validation("level", "Level must match the endpoint"));
    }
    let filter = Filter {
        level: Some(level),
        parent_code: parent_code(query.parent_code.as_deref())?,
        type_key: query.type_key.as_deref(),
        search: parse_search(query.q.as_deref())?,
        sort: sort(query.sort.as_deref())?,
    };
    let snapshot = resolve(state, query.dataset_version.as_deref()).await?;
    check_type(&state.pool, filter.type_key).await?;
    let items = repository::list(&state.pool, snapshot.id, &filter, None).await?;
    Ok(snapshot.attach(UnitList { items }))
}

pub(super) async fn detail_at_level(
    state: &ApiState,
    code: &str,
    version: Option<&str>,
    level: i16,
) -> Result<SnapshotData<Detail>, ApiError> {
    if validate_code(code, "code")? != level {
        return Err(validation(
            "code",
            if level == 1 {
                "Use a 2-digit province code"
            } else {
                "Use a 5-digit ward code"
            },
        ));
    }
    load_detail(state, code, version, level).await
}

pub(super) async fn list(
    state: &ApiState,
    query: &ListQuery,
) -> Result<SnapshotData<Page<Unit>>, ApiError> {
    if query.level.is_some_and(|level| !matches!(level, 1 | 2)) {
        return Err(validation("level", "Use level 1 or 2"));
    }
    let parent_code = parent_code(query.parent_code.as_deref())?;
    let page = PageRequest::new(query.limit, query.offset)?;
    let filter = Filter {
        level: query.level,
        parent_code,
        type_key: query.type_key.as_deref(),
        search: parse_search(query.q.as_deref())?,
        sort: sort(query.sort.as_deref())?,
    };
    let snapshot = resolve(state, query.dataset_version.as_deref()).await?;
    let key = lifetime(&filter, page).map(|ttl| {
        snapshot.cache_key(
            "units",
            (
                filter.level,
                filter.parent_code,
                filter.type_key,
                &filter.search,
                filter.sort,
                page,
            ),
            ttl,
        )
    });
    let load = async {
        check_type(&state.pool, filter.type_key).await?;
        let items = repository::list(&state.pool, snapshot.id, &filter, Some(page)).await?;
        Ok::<_, ApiError>(page.finish(items))
    };
    let data = state.cache.load(key, load).await?;
    Ok(snapshot.attach(data))
}

pub(super) async fn detail(
    state: &ApiState,
    code: &str,
    version: Option<&str>,
) -> Result<SnapshotData<Detail>, ApiError> {
    let level = validate_code(code, "code")?;
    load_detail(state, code, version, level).await
}

async fn load_detail(
    state: &ApiState,
    code: &str,
    version: Option<&str>,
    level: i16,
) -> Result<SnapshotData<Detail>, ApiError> {
    let snapshot = resolve(state, version).await?;
    let key = snapshot.cache_key("unit", code, Lifetime::Unit);
    let data = state
        .cache
        .load(Some(key), async {
            repository::detail(&state.pool, snapshot.id, level, code)
                .await?
                .ok_or_else(ApiError::not_found)
        })
        .await?;
    Ok(snapshot.attach(data))
}

pub(super) async fn children(
    state: &ApiState,
    code: &str,
    query: &ChildrenQuery,
) -> Result<SnapshotData<Page<Unit>>, ApiError> {
    let level = validate_code(code, "code")?;
    let page = PageRequest::new(query.limit, query.offset)?;
    let filter = Filter {
        level: Some(2),
        parent_code: Some(code),
        type_key: query.type_key.as_deref(),
        search: parse_search(query.q.as_deref())?,
        sort: sort(query.sort.as_deref())?,
    };
    let snapshot = resolve(state, query.dataset_version.as_deref()).await?;
    let key = lifetime(&filter, page).map(|ttl| {
        snapshot.cache_key(
            "children",
            (code, filter.type_key, &filter.search, filter.sort, page),
            ttl,
        )
    });
    let load = async {
        check_type(&state.pool, filter.type_key).await?;
        if !repository::unit_exists(&state.pool, snapshot.id, level, code).await? {
            return Err(ApiError::not_found());
        }
        let items = if level == 1 {
            repository::list(&state.pool, snapshot.id, &filter, Some(page)).await?
        } else {
            Vec::new()
        };
        Ok(page.finish(items))
    };
    let data = state.cache.load(key, load).await?;
    Ok(snapshot.attach(data))
}
