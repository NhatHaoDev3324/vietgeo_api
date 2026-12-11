use sqlx::PgPool;

use crate::{
    api::{
        query::{Page, PageRequest, validate_version},
        snapshot::resolve,
    },
    cache::{Cache, Lifetime},
    response::ApiError,
};

use super::{
    dto::{Changes, ChangesQuery, Metadata},
    repository,
};

pub(super) async fn list(pool: &PgPool, request: PageRequest) -> Result<Page<Metadata>, ApiError> {
    Ok(request.finish(repository::list(pool, request).await?))
}

pub(super) async fn current(pool: &PgPool, cache: &Cache) -> Result<Metadata, ApiError> {
    let snapshot = resolve(pool, None).await?;
    let key = snapshot.cache_key("dataset-current", (), Lifetime::Metadata);
    cache
        .load(Some(key), async {
            let mut metadata = repository::metadata(pool, &snapshot.version)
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
    to: String,
    query: ChangesQuery,
) -> Result<Changes, ApiError> {
    validate_version(&to, "version")?;
    validate_version(&query.from, "from")?;
    let page = PageRequest::new(query.limit, query.offset)?;
    let (counts, diffs, mapping_counts) = repository::compare(pool, &query.from, &to)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let items = diffs
        .into_iter()
        .skip(page.offset() as usize)
        .take(page.limit_plus_one() as usize)
        .collect();
    Ok(Changes {
        from: query.from,
        to,
        counts,
        mapping_counts,
        page: page.finish(items),
    })
}
