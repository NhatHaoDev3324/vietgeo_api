use crate::response::{ApiError, ValidationErrors};

use super::{
    dto::ListQuery,
    model::{Filter, Locale, Search, Sort},
};

const MAX_QUERY_LENGTH: usize = 120;

#[derive(Clone, Copy)]
pub(in crate::modules) enum Catalog {
    Historical,
    Current,
}

impl Catalog {
    fn includes_districts(self) -> bool {
        matches!(self, Self::Historical)
    }

    fn has_type(self, key: &str) -> bool {
        match key {
            "province" | "central_city" | "ward" | "commune" => true,
            "district" | "urban_district" | "town" | "provincial_city" | "municipal_city"
            | "township" => self.includes_districts(),
            "special_zone" => !self.includes_districts(),
            _ => false,
        }
    }

    pub(in crate::modules) fn filter(
        self,
        query: &ListQuery,
        level: i16,
    ) -> Result<Filter<'_>, ApiError> {
        let locale = parse_locale(query.local.as_deref())?;
        let historical = self.includes_districts();
        let ward_level = if historical { 3 } else { 2 };
        let parent_code = query.parent_code.as_deref();
        if let Some(code) = parent_code {
            if level != ward_level {
                return Err(ApiError::bad_request());
            }
            if !(is_code(code, 2) || historical && is_code(code, 3)) {
                return Err(validation(
                    "parent_code",
                    if historical {
                        "Use a 2-digit province code or a 3-digit district code"
                    } else {
                        "Use a 2-digit province code"
                    },
                ));
            }
        }
        if query
            .level
            .is_some_and(|value| value != level && !(historical && value == 1))
        {
            return Err(validation("level", "Level must match the endpoint"));
        }
        let type_key = query.type_key.as_deref();
        if type_key.is_some_and(|key| !self.has_type(key)) {
            return Err(validation(
                "type",
                "Use a type key from the administrative catalog",
            ));
        }
        let sort = match query.sort.as_deref() {
            None | Some("code") => Sort::Code,
            Some("name") => Sort::Name,
            _ => return Err(validation("sort", "Use code or name")),
        };
        Ok(Filter {
            level,
            locale,
            parent_code,
            type_key,
            search: parse_search(query.q.as_deref(), historical)?,
            sort,
        })
    }

    pub(in crate::modules) fn validate_detail_code(
        self,
        code: &str,
        level: i16,
    ) -> Result<(), ApiError> {
        let (width, message) = match level {
            1 => (2, "Use a 2-digit province code"),
            2 if self.includes_districts() => (3, "Use a 3-digit district code"),
            _ => (5, "Use a 5-digit ward code"),
        };
        if !is_code(code, width) {
            return Err(validation("code", message));
        }
        Ok(())
    }
}

pub(in crate::modules) fn parse_locale(value: Option<&str>) -> Result<Locale, ApiError> {
    match value {
        None | Some("vn") => Ok(Locale::Vn),
        Some("en") => Ok(Locale::En),
        _ => Err(validation("local", "Use vn or en")),
    }
}

fn validation(field: &'static str, message: &'static str) -> ApiError {
    let mut errors = ValidationErrors::default();
    errors.add(field, message);
    ApiError::validation_error(errors)
}

pub(in crate::modules) fn is_code(text: &str, width: usize) -> bool {
    text.len() == width && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn parse_search(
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
