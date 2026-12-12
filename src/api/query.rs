use serde::Serialize;

use crate::response::{ApiError, ValidationErrors};

const MAX_QUERY_LENGTH: usize = 120;

pub(super) fn validation(field: &'static str, message: &'static str) -> ApiError {
    let mut errors = ValidationErrors::default();
    errors.add(field, message);
    ApiError::validation_error(errors)
}

pub(super) fn is_code(text: &str, width: usize) -> bool {
    text.len() == width && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[derive(Serialize)]
pub(super) enum Search<'a> {
    Code(&'a str),
    Name(String),
}

pub(super) fn parse_search(
    value: Option<&str>,
    includes_districts: bool,
) -> Result<Option<Search<'_>>, ApiError> {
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
        match text.len() {
            2 | 5 => {}
            3 if includes_districts => {}
            _ => {
                return Err(validation(
                    "q",
                    if includes_districts {
                        "Use a 2-digit, 3-digit, or 5-digit administrative code"
                    } else {
                        "Use a 2-digit or 5-digit administrative code"
                    },
                ));
            }
        }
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
            parse_search(Some(" 00008 "), false).unwrap(),
            Some(Search::Code("00008"))
        ));
        assert!(
            matches!(parse_search(Some("ĐÀ NẴNG"), false).unwrap(), Some(Search::Name(value)) if value == "đà nẵng")
        );
        assert!(matches!(
            parse_search(Some("001"), true).unwrap(),
            Some(Search::Code("001"))
        ));
        assert!(parse_search(Some("001"), false).is_err());
        assert!(parse_search(Some("  "), false).is_err());
        assert!(parse_search(Some(&"à".repeat(121)), false).is_err());
    }
}
