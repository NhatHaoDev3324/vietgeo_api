//! Chuẩn hóa yêu cầu chuyển đổi địa chỉ giữa V1 và V2.

use crate::types::{ApiVersion, ConversionOptions, NewAddressRequest, OldAddressRequest};

/// Xây dựng body cho endpoint /api/cv/old-to-new (V1 → V2).
pub fn build_old_to_new(
    body: &OldAddressRequest,
    _options: &ConversionOptions,
) -> OldAddressRequest {
    OldAddressRequest {
        province_code: body.province_code.clone(),
        district_code: body.district_code.clone(),
        ward_code: body.ward_code.clone(),
    }
}

/// Xây dựng body cho endpoint /api/cv/new-to-old (V2 → V1).
pub fn build_new_to_old(
    body: &NewAddressRequest,
    _options: &ConversionOptions,
) -> NewAddressRequest {
    NewAddressRequest {
        province_code: body.province_code.clone(),
        ward_code: body.ward_code.clone(),
    }
}

/// Chuẩn hóa tùy chọn chuyển đổi, ném lỗi nếu from/to không hợp lệ hoặc bằng nhau.
pub fn resolve_conversion_options(
    options: &ConversionOptions,
) -> Result<(ApiVersion, ApiVersion), String> {
    if options.from == options.to {
        return Err(format!(
            "Cannot convert from {:?} to {:?}: versions must differ",
            options.from, options.to
        ));
    }
    Ok((options.from, options.to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_old_to_new_keeps_fields() {
        let body = OldAddressRequest {
            province_code: "01".into(),
            district_code: Some("001".into()),
            ward_code: Some("00016".into()),
        };
        let result = build_old_to_new(
            &body,
            &ConversionOptions {
                from: ApiVersion::V1,
                to: ApiVersion::V2,
            },
        );
        assert_eq!(result.province_code, "01");
        assert_eq!(result.district_code, Some("001".into()));
        assert_eq!(result.ward_code, Some("00016".into()));
    }

    #[test]
    fn build_new_to_old_keeps_fields() {
        let body = NewAddressRequest {
            province_code: "01".into(),
            ward_code: "26734".into(),
        };
        let result = build_new_to_old(
            &body,
            &ConversionOptions {
                from: ApiVersion::V2,
                to: ApiVersion::V1,
            },
        );
        assert_eq!(result.province_code, "01");
        assert_eq!(result.ward_code, "26734");
    }

    #[test]
    fn resolve_conversion_options_ok() {
        let (from, to) = resolve_conversion_options(&ConversionOptions {
            from: ApiVersion::V1,
            to: ApiVersion::V2,
        })
        .unwrap();
        assert_eq!(from, ApiVersion::V1);
        assert_eq!(to, ApiVersion::V2);
    }

    #[test]
    fn resolve_conversion_options_rejects_same_version() {
        let err = resolve_conversion_options(&ConversionOptions {
            from: ApiVersion::V1,
            to: ApiVersion::V1,
        })
        .unwrap_err();
        assert!(err.contains("V1"));
    }
}
