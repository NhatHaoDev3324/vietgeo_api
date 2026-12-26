use std::{collections::HashMap, sync::LazyLock};

use serde::Deserialize;

use crate::{
    AddressPathV1, AddressPathV2, ConversionAddress, ConversionResult, ConversionStatus,
    DistrictPathV1, DistrictUnit, Locale, ProvinceUnit, VietGeoError, VietGeoResult, WardUnit,
};

#[derive(Deserialize)]
pub(super) struct Row {
    pub(super) code: String,
    parent_code: Option<String>,
    name: String,
    full_name: String,
    #[serde(rename = "type")]
    label: String,
    slug: String,
    name_en: String,
    full_name_en: String,
    #[serde(rename = "type_en")]
    label_en: String,
    slug_en: String,
}

impl Row {
    pub(super) fn display(&self, locale: Locale) -> [&str; 4] {
        match locale {
            Locale::Vn => [&self.name, &self.full_name, &self.label, &self.slug],
            Locale::En => [
                &self.name_en,
                &self.full_name_en,
                &self.label_en,
                &self.slug_en,
            ],
        }
    }
}

macro_rules! unit {
    ($kind:ident, $row:expr, $locale:expr $(, $field:ident: $value:expr)*) => {{
        let row = $row;
        let [name, full_name, type_label, slug] = row.display($locale);
        $kind {
            code: row.code.clone(),
            name: name.into(),
            full_name: full_name.into(),
            type_label: type_label.into(),
            slug: slug.into(),
            $($field: $value,)*
        }
    }};
}
pub(super) use unit;

pub(super) struct Catalog {
    rows: Vec<Row>,
    children: Vec<Vec<usize>>,
    provinces: Vec<usize>,
    slug_parents: [HashMap<usize, HashMap<String, Vec<usize>>>; 2],
}

pub(super) static OLD: LazyLock<Catalog> =
    LazyLock::new(|| Catalog::parse(include_str!("data/v1.json")));
pub(super) static CURRENT: LazyLock<Catalog> =
    LazyLock::new(|| Catalog::parse(include_str!("data/v2.json")));

impl Catalog {
    fn parse(json: &str) -> Self {
        let rows: Vec<Row> = serde_json::from_str(json).expect("Dữ liệu danh mục đóng gói hợp lệ");
        let mut children = vec![Vec::new(); rows.len()];
        let mut provinces = Vec::new();
        let mut slug_parents: [HashMap<usize, HashMap<String, Vec<usize>>>; 2] =
            std::array::from_fn(|_| HashMap::new());
        for (i, row) in rows.iter().enumerate() {
            if let Some(parent) = &row.parent_code {
                children[index(&rows, parent).expect("Dữ liệu đóng gói có đủ cấp cha")].push(i);
            } else {
                provinces.push(i);
            }
            if row.code.len() == 2 || row.code.len() == 3 {
                for (locale, slug) in [(0, &row.slug), (1, &row.slug_en)] {
                    slug_parents[locale]
                        .entry(row.code.len())
                        .or_default()
                        .entry(slug.clone())
                        .or_default()
                        .push(i);
                }
            }
        }
        Self {
            rows,
            children,
            provinces,
            slug_parents,
        }
    }

    pub(super) fn provinces(&self) -> impl Iterator<Item = &Row> {
        self.provinces.iter().map(|&i| &self.rows[i])
    }

    pub(super) fn children(&self, row: &Row) -> impl Iterator<Item = &Row> {
        let i = index(&self.rows, &row.code).expect("Đơn vị thuộc danh mục này");
        self.children[i].iter().map(|&j| &self.rows[j])
    }

    pub(super) fn find(&self, code: &str) -> VietGeoResult<&Row> {
        let i = index(&self.rows, code).ok_or_else(|| not_found(code))?;
        Ok(&self.rows[i])
    }

    pub(super) fn parent(&self, row: &Row) -> &Row {
        self.find(row.parent_code.as_deref().expect("Đơn vị có cấp cha"))
            .expect("Dữ liệu đóng gói có đủ cấp cha")
    }

    pub(super) fn lookup(&self, code: &str, width: usize) -> VietGeoResult<&Row> {
        validate_code(code, width, "code")?;
        self.find(code)
    }

    pub(super) fn list<T>(
        &self,
        parent: &str,
        width: usize,
        locale: Locale,
        project: impl Fn(&Row) -> T,
    ) -> VietGeoResult<Vec<T>> {
        let numeric = parent.bytes().all(|b| b.is_ascii_digit());
        if numeric
            && parent.len() == width
            && let Some(i) = index(&self.rows, parent)
        {
            return Ok(self.children(&self.rows[i]).map(project).collect());
        }
        if parent.len() > 120
            || !parent.split('-').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            })
        {
            return Err(VietGeoError::Validation {
                field: "code",
                message: "Dùng mã hoặc slug hợp lệ",
            });
        }
        let locale_index = match locale {
            Locale::Vn => 0,
            Locale::En => 1,
        };
        let parents = self.slug_parents[locale_index]
            .get(&width)
            .and_then(|by_slug| by_slug.get(parent));
        let Some(parents) = parents else {
            if numeric {
                let row = self.lookup(parent, width)?;
                return Ok(self.children(row).map(project).collect());
            }
            return Err(not_found(parent));
        };
        let Some(&first) = parents.first() else {
            return Err(not_found(parent));
        };
        if parents.len() == 1 {
            return Ok(self.children[first]
                .iter()
                .map(|&i| project(&self.rows[i]))
                .collect());
        }
        let mut matches: Vec<usize> = Vec::new();
        for &parent in parents {
            matches.extend(&self.children[parent]);
        }
        matches.sort_unstable();
        Ok(matches
            .into_iter()
            .map(|i| project(&self.rows[i]))
            .collect())
    }
}

fn index(rows: &[Row], code: &str) -> Option<usize> {
    rows.binary_search_by(|row| row.code.as_str().cmp(code))
        .ok()
}

fn not_found(code: &str) -> VietGeoError {
    VietGeoError::NotFound { code: code.into() }
}

fn validate_code(code: &str, width: usize, field: &'static str) -> VietGeoResult<()> {
    if code.len() != width || !code.bytes().all(|b| b.is_ascii_digit()) {
        let message = match width {
            2 => "Dùng mã tỉnh gồm 2 chữ số ASCII",
            3 => "Dùng mã huyện gồm 3 chữ số ASCII",
            _ => "Dùng mã cấp xã gồm 5 chữ số ASCII",
        };
        return Err(VietGeoError::Validation { field, message });
    }
    Ok(())
}

pub(super) fn old_district_path(row: &Row, locale: Locale) -> DistrictPathV1 {
    DistrictPathV1 {
        province: unit!(ProvinceUnit, OLD.parent(row), locale),
        district: unit!(DistrictUnit, row, locale),
    }
}

pub(super) fn old_ward_path(row: &Row, locale: Locale) -> AddressPathV1 {
    let path = old_district_path(OLD.parent(row), locale);
    AddressPathV1 {
        province: path.province,
        district: path.district,
        ward: unit!(WardUnit, row, locale),
    }
}

pub(super) fn current_ward_path(row: &Row, locale: Locale) -> AddressPathV2 {
    AddressPathV2 {
        province: unit!(ProvinceUnit, CURRENT.parent(row), locale),
        ward: unit!(WardUnit, row, locale),
    }
}

#[derive(Deserialize)]
struct Mapping {
    status: ConversionStatus,
    targets: Vec<String>,
}

static MAPPINGS: LazyLock<[HashMap<String, Mapping>; 2]> = LazyLock::new(|| {
    serde_json::from_str(include_str!("data/conversions.json"))
        .expect("Dữ liệu chuyển đổi đóng gói hợp lệ")
});

#[derive(Clone, Copy)]
pub(super) enum Version {
    V1,
    V2,
}

impl Version {
    pub(super) fn catalog(self) -> &'static Catalog {
        match self {
            Self::V1 => &OLD,
            Self::V2 => &CURRENT,
        }
    }

    fn address(self, code: &str, locale: Locale) -> ConversionAddress {
        let row = self
            .catalog()
            .find(code)
            .expect("Đích chuyển đổi tồn tại trong dữ liệu đóng gói");
        if row.parent_code.is_none() {
            return ConversionAddress {
                province: unit!(ProvinceUnit, row, locale),
                district: None,
                ward: None,
            };
        }
        match self {
            Self::V1 if row.code.len() == 3 => {
                let path = old_district_path(row, locale);
                ConversionAddress {
                    province: path.province,
                    district: Some(path.district),
                    ward: None,
                }
            }
            Self::V1 => {
                let path = old_ward_path(row, locale);
                ConversionAddress {
                    province: path.province,
                    district: Some(path.district),
                    ward: Some(path.ward),
                }
            }
            Self::V2 => {
                let path = current_ward_path(row, locale);
                ConversionAddress {
                    province: path.province,
                    district: None,
                    ward: Some(path.ward),
                }
            }
        }
    }

    pub(super) fn convert(
        self,
        province: &str,
        district: Option<&str>,
        ward: Option<&str>,
        locale: Locale,
    ) -> VietGeoResult<ConversionResult> {
        validate_code(province, 2, "province_code")?;
        if let Some(district) = district {
            validate_code(district, 3, "district_code")?;
        }
        if let Some(ward) = ward {
            validate_code(ward, 5, "ward_code")?;
        }
        let catalog = self.catalog();
        catalog.find(province)?;
        let district_row = district.map(|code| catalog.find(code)).transpose()?;
        let ward_row = ward.map(|code| catalog.find(code)).transpose()?;
        if district_row.is_some_and(|row| row.parent_code.as_deref() != Some(province)) {
            return Err(VietGeoError::Validation {
                field: "district_code",
                message: "Huyện không thuộc tỉnh đã chọn",
            });
        }
        if let Some(row) = ward_row {
            let parent = catalog.parent(row);
            let source_province = match self {
                Self::V1 => parent.parent_code.as_deref(),
                Self::V2 => Some(parent.code.as_str()),
            };
            if source_province != Some(province) {
                return Err(VietGeoError::Validation {
                    field: "ward_code",
                    message: "Đơn vị cấp xã không thuộc tỉnh đã chọn",
                });
            }
            if district.is_some_and(|code| code != parent.code) {
                return Err(VietGeoError::Validation {
                    field: "ward_code",
                    message: "Đơn vị cấp xã không thuộc huyện đã chọn",
                });
            }
        }
        let (mapping, target) = match self {
            Self::V1 => (&MAPPINGS[0], Self::V2),
            Self::V2 => (&MAPPINGS[1], Self::V1),
        };
        Ok(match mapping.get(ward.or(district).unwrap_or(province)) {
            Some(found) => ConversionResult {
                status: found.status,
                targets: found
                    .targets
                    .iter()
                    .map(|code| target.address(code, locale))
                    .collect(),
            },
            None => ConversionResult {
                status: ConversionStatus::NoMapping,
                targets: Vec::new(),
            },
        })
    }
}
