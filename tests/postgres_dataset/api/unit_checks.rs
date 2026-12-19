use serde_json::Value;

use crate::suite::harness::code;

pub(super) fn expected_slug(name: &str) -> String {
    use unicode_normalization::UnicodeNormalization;

    name.nfd()
        .map(|c| match c {
            'Đ' | 'đ' => 'd',
            _ => c.to_ascii_lowercase(),
        })
        .filter(|c| c.is_ascii_alphanumeric() || c.is_ascii_whitespace() || *c == '-')
        .collect::<String>()
        .split(|c: char| c.is_ascii_whitespace() || c == '-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

pub(super) fn assert_unit(actual: &Value, expected: &Value, children: Option<&str>) {
    let code = code(expected);
    let object = actual.as_object().expect("unit must be an object");
    assert_eq!(
        object.len(),
        if children.is_some() { 6 } else { 5 },
        "unit {code}: {actual}"
    );
    for field in ["code", "name", "full_name"] {
        assert!(
            actual[field].is_string(),
            "unit {code} field {field}: {actual}"
        );
        assert_eq!(actual[field], expected[field], "unit {code} field {field}");
    }
    let label = match expected["type"].as_str().unwrap() {
        "province" => "Tỉnh",
        "central_city" | "provincial_city" | "municipal_city" => "Thành phố",
        "district" => "Huyện",
        "urban_district" => "Quận",
        "town" => "Thị xã",
        "commune" => "Xã",
        "ward" => "Phường",
        "township" => "Thị trấn",
        "special_zone" => "Đặc khu",
        key => panic!("unknown fixture type: {key}"),
    };
    assert_eq!(actual["type"], label, "unit {code} field type");
    assert_eq!(
        actual["slug"],
        expected_slug(expected["name"].as_str().unwrap()),
        "unit {code} field slug"
    );
    if let Some(key) = children {
        assert!(actual[key].is_array(), "unit {code}: expected {key} array");
    }
}

pub(super) fn assert_units<'a>(
    path: &str,
    actual: &[Value],
    expected: impl IntoIterator<Item = &'a Value, IntoIter: ExactSizeIterator>,
    children: Option<&str>,
) {
    let expected = expected.into_iter();
    assert_eq!(actual.len(), expected.len(), "{path}: row count");
    for (actual, expected) in actual.iter().zip(expected) {
        assert_unit(actual, expected, children);
    }
}

pub(super) fn assert_field_error(path: &str, field: &str, errors: &Value) {
    assert_eq!(errors.as_object().unwrap().len(), 1, "{path}: {errors}");
    let messages = errors[field]
        .as_array()
        .unwrap_or_else(|| panic!("{path}: {errors}"));
    assert!(
        !messages.is_empty() && messages.iter().all(Value::is_string),
        "{path}: {errors}"
    );
}

pub(super) fn find<'a>(rows: &'a [Value], target: &str) -> &'a Value {
    rows.iter().find(|unit| code(unit) == target).unwrap()
}
