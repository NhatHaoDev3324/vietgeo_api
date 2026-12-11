use serde::{Deserialize, Serialize};

use crate::response::{ApiError, ValidationErrors};

const DEFAULT_LIMIT: u32 = 20;
const MAX_LIMIT: u32 = 100;
const MAX_QUERY_LENGTH: usize = 120;

#[derive(Clone, Copy, Serialize)]
pub(super) struct PageRequest {
    limit: u32,
    offset: u32,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Page<T> {
    items: Vec<T>,
    pagination: Pagination,
}

#[derive(Deserialize, Serialize)]
struct Pagination {
    limit: u32,
    offset: u32,
    has_more: bool,
}

impl PageRequest {
    pub(super) fn new(limit: Option<u32>, offset: Option<u32>) -> Result<Self, ApiError> {
        let limit = limit.unwrap_or(DEFAULT_LIMIT);
        if !(1..=MAX_LIMIT).contains(&limit) {
            return Err(validation("limit", "Must be between 1 and 100"));
        }
        Ok(Self {
            limit,
            offset: offset.unwrap_or_default(),
        })
    }

    pub(super) fn limit_plus_one(self) -> i64 {
        i64::from(self.limit) + 1
    }

    pub(super) fn offset(self) -> i64 {
        self.offset.into()
    }

    pub(super) fn finish<T>(self, mut items: Vec<T>) -> Page<T> {
        let has_more = items.len() > self.limit as usize;
        items.truncate(self.limit as usize);
        Page {
            items,
            pagination: Pagination {
                limit: self.limit,
                offset: self.offset,
                has_more,
            },
        }
    }
}

pub(super) fn validation(field: &'static str, message: &'static str) -> ApiError {
    let mut errors = ValidationErrors::default();
    errors.add(field, message);
    ApiError::validation_error(errors)
}

pub(super) fn validate_code(value: &str, field: &'static str) -> Result<i16, ApiError> {
    match value.len() {
        2 | 5 if value.bytes().all(|byte| byte.is_ascii_digit()) => {
            Ok(if value.len() == 2 { 1 } else { 2 })
        }
        _ => Err(validation(
            field,
            "Use a 2-digit or 5-digit administrative code",
        )),
    }
}

pub(super) fn validate_version(value: &str, field: &'static str) -> Result<(), ApiError> {
    if crate::dataset::is_version_key(value) {
        Ok(())
    } else {
        Err(validation(
            field,
            "Use a version key of 1–96 ASCII letters, digits, dots, underscores, or hyphens; 'none' is reserved",
        ))
    }
}

#[derive(Serialize)]
pub(super) enum Search<'a> {
    Code(&'a str),
    Name(String),
}

pub(super) fn parse_search(value: Option<&str>) -> Result<Option<Search<'_>>, ApiError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let text = value.trim();
    if text.is_empty()
        || text.chars().take(MAX_QUERY_LENGTH + 1).count() > MAX_QUERY_LENGTH
        || text.chars().any(char::is_control)
    {
        return Err(validation(
            "q",
            "Use 1–120 characters without control characters",
        ));
    }
    if text.bytes().all(|byte| byte.is_ascii_digit()) {
        validate_code(text, "q")?;
        Ok(Some(Search::Code(text)))
    } else {
        Ok(Some(Search::Name(text.to_lowercase())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_preserves_leading_zeroes_and_folds_vietnamese() {
        assert!(matches!(
            parse_search(Some(" 00008 ")).unwrap(),
            Some(Search::Code("00008"))
        ));
        assert!(
            matches!(parse_search(Some("ĐÀ NẴNG")).unwrap(), Some(Search::Name(value)) if value == "đà nẵng")
        );
        assert!(parse_search(Some("123")).is_err());
        assert!(parse_search(Some("  ")).is_err());
        assert!(parse_search(Some(&"à".repeat(121))).is_err());
    }

    #[test]
    fn page_uses_extra_row_without_returning_it() {
        let request = PageRequest::new(Some(2), Some(17)).unwrap();
        assert_eq!(request.limit_plus_one(), 3);
        assert_eq!(request.offset(), 17);
        let page = request.finish(vec!["01", "04", "08"]);
        assert_eq!(page.items, ["01", "04"]);
        assert!(page.pagination.has_more);
        assert!(!request.finish(vec!["01", "04"]).pagination.has_more);
        assert!(PageRequest::new(Some(101), None).is_err());
    }
}
