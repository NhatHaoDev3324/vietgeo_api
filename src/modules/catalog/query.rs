use crate::response::{ApiError, ValidationErrors};

use super::{
    dto::ListQuery,
    model::{Filter, Locale, Sort},
};

#[derive(Clone, Copy)]
pub(in crate::modules) enum Catalog {
    Historical,
    Current,
}

pub(in crate::modules) enum DetailValue<'a> {
    Code(&'a str),
    Slug(&'a str),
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
        let district_level = historical && level == 2;
        let parent_code = query.parent_code.as_deref();
        if let Some(code) = parent_code {
            if level != ward_level && !district_level {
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
        let type_key = query.type_key.as_deref();
        if type_key.is_some_and(|key| !self.has_type(key)) {
            return Err(validation(
                "type",
                "Use a type key from the administrative catalog",
            ));
        }
        let slug = query.slug.as_deref();
        if let Some(slug) = slug
            && !is_slug(slug)
        {
            return Err(validation(
                "slug",
                "Use a lowercase slug of letters, digits and single hyphens",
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
            slug,
            sort,
        })
    }

    pub(in crate::modules) fn classify_detail(
        self,
        value: &str,
        level: i16,
    ) -> Result<DetailValue<'_>, ApiError> {
        if value.bytes().all(|byte| byte.is_ascii_digit()) {
            self.validate_detail_code(value, level)?;
            Ok(DetailValue::Code(value))
        } else if is_slug(value) {
            Ok(DetailValue::Slug(value))
        } else {
            Err(validation("code", "Use a valid code or slug"))
        }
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

    fn list_query(parent_code: Option<&str>) -> ListQuery {
        ListQuery {
            parent_code: parent_code.map(str::to_owned),
            type_key: None,
            slug: None,
            sort: None,
            local: None,
        }
    }

    #[test]
    fn slug_filter_accepts_lowercase_slug_values() {
        for slug in ["a", "a-b", "12", "phuong-1", "ha-noi"] {
            let mut query = list_query(None);
            query.slug = Some(slug.to_owned());
            let filter = Catalog::Current
                .filter(&query, 2)
                .unwrap_or_else(|error| panic!("slug {slug:?}: {error:?}"));
            assert_eq!(filter.slug, Some(slug));
        }
    }

    #[test]
    fn slug_filter_rejects_invalid_values() {
        for slug in [
            "",
            "AB",
            "a_b",
            "a--b",
            "-a",
            "a-",
            "a b",
            "à",
            "a-b!",
            &"a".repeat(121),
        ] {
            let mut query = list_query(None);
            query.slug = Some(slug.to_owned());
            assert!(Catalog::Current.filter(&query, 2).is_err(), "slug {slug:?}");
        }
    }

    #[test]
    fn slug_filter_is_not_default() {
        let mut query = list_query(None);
        query.slug = Some("ha-noi".to_owned());
        let filter = Catalog::Current.filter(&query, 2).unwrap();
        assert!(!filter.is_default());
        assert!(
            Catalog::Current
                .filter(&list_query(None), 2)
                .unwrap()
                .is_default()
        );
    }

    #[test]
    fn classify_detail_accepts_codes_and_slugs() {
        assert!(matches!(
            Catalog::Historical.classify_detail("01", 1),
            Ok(DetailValue::Code("01"))
        ));
        assert!(matches!(
            Catalog::Historical.classify_detail("ha-noi", 1),
            Ok(DetailValue::Slug("ha-noi"))
        ));
        assert!(matches!(
            Catalog::Current.classify_detail("00008", 2),
            Ok(DetailValue::Code("00008"))
        ));
        assert!(Catalog::Historical.classify_detail("1", 1).is_err());
        assert!(Catalog::Current.classify_detail("12", 2).is_err());
        assert!(Catalog::Current.classify_detail("HA_NOI", 2).is_err());
        assert!(Catalog::Current.classify_detail("a_b", 2).is_err());
        assert!(Catalog::Current.classify_detail("tan-thanh", 2).is_ok());
    }

    #[test]
    fn historical_filter_accepts_parent_code_on_district_and_ward_levels() {
        for level in [2, 3] {
            for code in ["01", "001"] {
                let query = list_query(Some(code));
                let filter = Catalog::Historical
                    .filter(&query, level)
                    .unwrap_or_else(|error| panic!("level {level} code {code}: {error:?}"));
                assert_eq!(filter.parent_code, Some(code));
            }
        }
    }

    #[test]
    fn historical_filter_rejects_parent_code_on_province_level() {
        assert!(
            Catalog::Historical
                .filter(&list_query(Some("01")), 1)
                .is_err()
        );
    }

    #[test]
    fn historical_filter_validates_parent_code_width() {
        for code in ["1", "0001", "abc", ""] {
            for level in [2, 3] {
                assert!(
                    Catalog::Historical
                        .filter(&list_query(Some(code)), level)
                        .is_err(),
                    "level {level} code {code:?}"
                );
            }
        }
    }

    #[test]
    fn current_filter_accepts_parent_code_only_on_ward_level() {
        let query = list_query(Some("01"));
        let filter = Catalog::Current.filter(&query, 2).unwrap();
        assert_eq!(filter.parent_code, Some("01"));
        assert!(Catalog::Current.filter(&list_query(Some("01")), 1).is_err());
        for code in ["1", "001", "abc", ""] {
            assert!(Catalog::Current.filter(&list_query(Some(code)), 2).is_err());
        }
    }

    #[test]
    fn detail_code_validation_matches_endpoint_level() {
        assert!(Catalog::Historical.validate_detail_code("01", 1).is_ok());
        assert!(Catalog::Historical.validate_detail_code("001", 2).is_ok());
        assert!(Catalog::Historical.validate_detail_code("00008", 3).is_ok());
        assert!(Catalog::Historical.validate_detail_code("001", 1).is_err());
        assert!(Catalog::Historical.validate_detail_code("01", 2).is_err());
        assert!(
            Catalog::Historical
                .validate_detail_code("00008", 2)
                .is_err()
        );
        assert!(Catalog::Current.validate_detail_code("01", 1).is_ok());
        assert!(Catalog::Current.validate_detail_code("00008", 2).is_ok());
        assert!(Catalog::Current.validate_detail_code("001", 2).is_err());
        assert!(Catalog::Current.validate_detail_code("01", 2).is_err());
    }
}
