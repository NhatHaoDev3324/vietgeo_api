use crate::response::{ApiError, ValidationErrors};

use super::model::{Catalog, Locale, PROVINCE, V1_DISTRICT};

#[derive(Clone, Copy)]
pub(super) enum LookupValue<'a> {
    Code(&'a str),
    Slug(&'a str),
}

impl Catalog {
    pub(super) fn classify_lookup(
        self,
        value: &str,
        level: i16,
    ) -> Result<LookupValue<'_>, ApiError> {
        if value.bytes().all(|byte| byte.is_ascii_digit()) {
            self.validate_code(value, level)?;
            Ok(LookupValue::Code(value))
        } else if is_slug(value) {
            Ok(LookupValue::Slug(value))
        } else {
            Err(validation("code", "Use a valid code or slug"))
        }
    }

    pub(super) fn validate_code(self, code: &str, level: i16) -> Result<(), ApiError> {
        let (width, message) = match level {
            PROVINCE => (2, "Use a 2-digit province code"),
            V1_DISTRICT if self.includes_districts() => (3, "Use a 3-digit district code"),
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

const MAX_SLUG_LENGTH: usize = 120;

pub(in crate::modules) fn is_slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_SLUG_LENGTH
        && value.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_lookup_accepts_codes_and_slugs() {
        assert!(matches!(
            Catalog::Historical.classify_lookup("01", 1),
            Ok(LookupValue::Code("01"))
        ));
        assert!(matches!(
            Catalog::Historical.classify_lookup("ha-noi", 1),
            Ok(LookupValue::Slug("ha-noi"))
        ));
        assert!(matches!(
            Catalog::Current.classify_lookup("00008", 2),
            Ok(LookupValue::Code("00008"))
        ));
        assert!(Catalog::Historical.classify_lookup("1", 1).is_err());
        assert!(Catalog::Current.classify_lookup("12", 2).is_err());
        assert!(Catalog::Current.classify_lookup("HA_NOI", 2).is_err());
        assert!(Catalog::Current.classify_lookup("a_b", 2).is_err());
        assert!(Catalog::Current.classify_lookup("tan-thanh", 2).is_ok());
    }

    #[test]
    fn lookup_code_validation_matches_endpoint_level() {
        assert!(Catalog::Historical.validate_code("01", 1).is_ok());
        assert!(Catalog::Historical.validate_code("001", 2).is_ok());
        assert!(Catalog::Historical.validate_code("00008", 3).is_ok());
        assert!(Catalog::Historical.validate_code("001", 1).is_err());
        assert!(Catalog::Historical.validate_code("01", 2).is_err());
        assert!(Catalog::Historical.validate_code("00008", 2).is_err());
        assert!(Catalog::Current.validate_code("01", 1).is_ok());
        assert!(Catalog::Current.validate_code("00008", 2).is_ok());
        assert!(Catalog::Current.validate_code("001", 2).is_err());
        assert!(Catalog::Current.validate_code("01", 2).is_err());
    }
}
