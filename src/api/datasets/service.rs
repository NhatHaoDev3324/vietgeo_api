use sqlx::PgPool;

use crate::{
    api::{
        ApiState,
        query::{Page, PageRequest, validate_version},
        snapshot::resolve,
    },
    cache::{Cache, Key, Lifetime},
    response::ApiError,
};

use super::{
    dto::{Changes, ChangesQuery, Metadata},
    repository,
};

pub(super) async fn list(pool: &PgPool, request: PageRequest) -> Result<Page<Metadata>, ApiError> {
    Ok(request.finish(repository::list(pool, request).await?))
}

pub(super) async fn current(state: &ApiState) -> Result<Metadata, ApiError> {
    let snapshot = resolve(state, None).await?;
    let key = snapshot.cache_key("dataset-current", (), Lifetime::Metadata);
    state
        .cache
        .load(Some(key), async {
            let mut metadata = repository::metadata(&state.pool, &snapshot.version)
                .await?
                .ok_or_else(ApiError::dataset_unavailable)?;
            // Represent the snapshot selected at request start, even if a publish races the second query.
            metadata.active = true;
            Ok(metadata)
        })
        .await
}

pub(super) async fn detail(pool: &PgPool, version: &str) -> Result<Metadata, ApiError> {
    validate_version(version, "version")?;
    repository::metadata(pool, version)
        .await?
        .ok_or_else(ApiError::not_found)
}

pub(super) async fn changes(
    pool: &PgPool,
    cache: &Cache,
    to: String,
    query: ChangesQuery,
) -> Result<Changes, ApiError> {
    validate_version(&to, "version")?;
    validate_version(&query.from, "from")?;
    let page = PageRequest::new(query.limit, query.offset)?;
    let (before, after) = repository::versions(pool, &query.from, &to)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let key = Key {
        snapshot_id: after.id,
        snapshot_hash: &after.hash,
        snapshot_version: &to,
        resource: "dataset-changes",
        params: (before.id, &before.hash, &query.from),
        lifetime: Lifetime::Metadata,
    };
    let comparison = cache
        .load(Some(key), repository::compare(pool, before.id, after.id))
        .await?;
    let counts = comparison.counts;
    let items = match comparison.items {
        Some(items) => items
            .into_iter()
            .skip(page.offset() as usize)
            .take(page.limit_plus_one() as usize)
            .collect(),
        None if page.offset() >= i64::from(counts.added + counts.changed + counts.absent) => {
            Vec::new()
        }
        None => repository::changes_page(pool, before.id, after.id, page).await?,
    };
    Ok(Changes {
        from: query.from,
        to,
        counts,
        mapping_counts: comparison.mapping_counts,
        page: page.finish(items),
    })
}
