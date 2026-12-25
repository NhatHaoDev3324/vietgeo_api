//! Tìm kiếm địa giới phía client trên dữ liệu đã cache.

use crate::types::{ApiVersion, ProvinceBranchV1, ProvinceBranchV2, UnitMatch};

/// Chuẩn hóa đơn vị từ các kiểu phản hồi backend thành cấu trúc tìm kiếm.
#[allow(dead_code)]
#[derive(Debug, Clone)]
struct UnitNode {
    code: String,
    name: String,
    full_name: String,
    type_label: String,
    slug: String,
    level: &'static str,
    version: ApiVersion,
    children: Vec<UnitNode>,
}

/// Trích xuất tất cả đơn vị từ cây dữ liệu V1 thành danh sách phẳng.
fn flatten_units_v1(data: &[ProvinceBranchV1]) -> Vec<UnitNode> {
    let mut result = Vec::new();

    for province in data {
        result.push(UnitNode {
            code: province.code.clone(),
            name: province.name.clone(),
            full_name: province.full_name.clone(),
            type_label: province.type_label.clone(),
            slug: province.slug.clone(),
            level: "province",
            version: ApiVersion::V1,
            children: Vec::new(),
        });

        for district in &province.districts {
            result.push(UnitNode {
                code: district.code.clone(),
                name: district.name.clone(),
                full_name: district.full_name.clone(),
                type_label: district.type_label.clone(),
                slug: district.slug.clone(),
                level: "district",
                version: ApiVersion::V1,
                children: Vec::new(),
            });

            for ward in &district.wards {
                result.push(UnitNode {
                    code: ward.code.clone(),
                    name: ward.name.clone(),
                    full_name: ward.full_name.clone(),
                    type_label: ward.type_label.clone(),
                    slug: ward.slug.clone(),
                    level: "ward",
                    version: ApiVersion::V1,
                    children: Vec::new(),
                });
            }
        }
    }

    result
}

/// Trích xuất tất cả đơn vị từ cây dữ liệu V2 thành danh sách phẳng.
fn flatten_units_v2(data: &[ProvinceBranchV2]) -> Vec<UnitNode> {
    let mut result = Vec::new();

    for province in data {
        result.push(UnitNode {
            code: province.code.clone(),
            name: province.name.clone(),
            full_name: province.full_name.clone(),
            type_label: province.type_label.clone(),
            slug: province.slug.clone(),
            level: "province",
            version: ApiVersion::V2,
            children: Vec::new(),
        });

        for ward in &province.wards {
            result.push(UnitNode {
                code: ward.code.clone(),
                name: ward.name.clone(),
                full_name: ward.full_name.clone(),
                type_label: ward.type_label.clone(),
                slug: ward.slug.clone(),
                level: "ward",
                version: ApiVersion::V2,
                children: Vec::new(),
            });
        }
    }

    result
}

/// Kiểm tra chuỗi có khớp từ khóa (không phân biệt hoa thường, bỏ dấu đơn giản).
pub(crate) fn matches(text: &str, keyword: &str) -> bool {
    fn normalize(s: &str) -> String {
        s.to_lowercase()
            .chars()
            .map(|c| match c {
                'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ'
                | 'ắ' | 'ặ' | 'ẳ' | 'ẵ' => 'a',
                'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ' => {
                    'e'
                }
                'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' => 'i',
                'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ'
                | 'ớ' | 'ợ' | 'ở' | 'ỡ' => 'o',
                'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ' => {
                    'u'
                }
                'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' => 'y',
                'đ' => 'd',
                _ => c,
            })
            .collect()
    }

    let n_text = normalize(text);
    let n_keyword = normalize(keyword);

    n_text.contains(&n_keyword)
}

/// Tìm kiếm địa giới theo mã, tên, hoặc slug.
pub fn search_units(
    data: &[ProvinceBranchV1],
    keyword: &str,
    version: ApiVersion,
) -> Vec<UnitMatch> {
    if keyword.trim().is_empty() {
        return Vec::new();
    }

    let units = flatten_units_v1(data);
    let kw = keyword.trim();

    let mut results: Vec<UnitMatch> = units
        .iter()
        .filter(|unit| {
            unit.code == kw
                || matches(&unit.name, kw)
                || matches(&unit.full_name, kw)
                || matches(&unit.slug, kw)
        })
        .map(|unit| UnitMatch {
            code: unit.code.clone(),
            name: unit.name.clone(),
            full_name: unit.full_name.clone(),
            type_label: unit.type_label.clone(),
            slug: unit.slug.clone(),
            level: unit.level.to_string(),
            version,
        })
        .collect();

    // Sắp xếp: mã chính xác trước, sau đó tên
    results.sort_by(|a, b| {
        let a_exact = if a.code == kw { 0 } else { 1 };
        let b_exact = if b.code == kw { 0 } else { 1 };
        a_exact.cmp(&b_exact).then_with(|| a.name.cmp(&b.name))
    });

    results
}

/// Lấy đơn vị theo mã duy nhất (V1).
pub fn get_unit_by_code(data: &[ProvinceBranchV1], code: &str) -> Option<UnitMatch> {
    let units = flatten_units_v1(data);
    units
        .into_iter()
        .find(|u| u.code == code)
        .map(|u| UnitMatch {
            code: u.code,
            name: u.name,
            full_name: u.full_name,
            type_label: u.type_label,
            slug: u.slug,
            level: u.level.to_string(),
            version: ApiVersion::V1,
        })
}

/// Lấy đơn vị theo mã duy nhất (V2).
pub fn get_unit_by_code_v2(data: &[ProvinceBranchV2], code: &str) -> Option<UnitMatch> {
    let units = flatten_units_v2(data);
    units
        .into_iter()
        .find(|u| u.code == code)
        .map(|u| UnitMatch {
            code: u.code,
            name: u.name,
            full_name: u.full_name,
            type_label: u.type_label,
            slug: u.slug,
            level: u.level.to_string(),
            version: ApiVersion::V2,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::DistrictBranchV1;

    fn province_v1() -> ProvinceBranchV1 {
        ProvinceBranchV1 {
            code: "01".into(),
            name: "Hà Nội".into(),
            full_name: "Thành phố Hà Nội".into(),
            type_label: "Thành phố".into(),
            slug: "ha-noi".into(),
            districts: vec![DistrictBranchV1 {
                code: "001".into(),
                name: "Ba Đình".into(),
                full_name: "Quận Ba Đình".into(),
                type_label: "Quận".into(),
                slug: "ba-dinh".into(),
                wards: vec![crate::types::WardUnit {
                    code: "00001".into(),
                    name: "Phúc Xá".into(),
                    full_name: "Phường Phúc Xá".into(),
                    type_label: "Phường".into(),
                    slug: "phuc-xa".into(),
                }],
            }],
        }
    }

    #[test]
    fn search_finds_by_exact_code() {
        let results = search_units(&[province_v1()], "00001", ApiVersion::V1);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].code, "00001");
        assert_eq!(results[0].level, "ward");
    }

    #[test]
    fn search_finds_by_name() {
        let results = search_units(&[province_v1()], "ba đình", ApiVersion::V1);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].code, "001");
    }

    #[test]
    fn search_returns_empty_for_no_match() {
        let results = search_units(&[province_v1()], "nonexistent", ApiVersion::V1);
        assert!(results.is_empty());
    }

    #[test]
    fn get_unit_by_code_finds_province() {
        let result = get_unit_by_code(&[province_v1()], "01");
        assert!(result.is_some());
        let matched = result.unwrap();
        assert_eq!(matched.code, "01");
        assert_eq!(matched.level, "province");
    }

    #[test]
    fn get_unit_by_code_returns_none_for_missing() {
        let result = get_unit_by_code(&[province_v1()], "99999");
        assert!(result.is_none());
    }
}
