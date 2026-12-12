use super::models::*;
use bigdecimal::{BigDecimal, Signed};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Number, value::RawValue};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
};

const META: &str = "manifest.json";
pub(super) const PROVINCES: &str = "provinces.json";
const MAPPINGS: &str = "mappings.json";
pub(super) const WARDS: &str = "wards.json";
const FILES: [&str; 4] = [META, PROVINCES, MAPPINGS, WARDS];
const FORMAT_VERSION: &str = "4";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format_version: String,
    built_on: String,
    law_coverage_through: String,
    files: ManifestFiles,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestFiles {
    provinces: FileMetadata,
    mappings: FileMetadata,
    wards: FileMetadata,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileMetadata {
    rows: i32,
    bytes: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProvinceRow {
    code: String,
    name: String,
    full_name: String,
    r#type: String,
    reported_ward_count: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WardRow<'a> {
    code: String,
    name: String,
    r#type: String,
    parent_code: String,
    parent_full_name: String,
    postal_code: String,
    #[serde(borrow)]
    area_km2: &'a RawValue,
    reported_population: Population,
    source_citation: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Population {
    Number(i64),
    Text(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MappingRow {
    from_code: String,
    from_name: String,
    from_district_name: String,
    from_province_name: String,
    to_code: String,
    to_name: String,
    parent_code: String,
    parent_full_name: String,
    scope_text: String,
    from_catalog_name: String,
}

#[derive(Clone, Copy)]
struct Location(&'static str, Option<usize>);

impl Location {
    fn invalid(self, field: &str, message: &'static str) -> DatasetError {
        DatasetError::input(self.0, self.1, field, message)
    }

    fn digits(self, value: &str, width: usize, field: &str) -> Result<(), DatasetError> {
        if value.len() == width && value.bytes().all(|byte| byte.is_ascii_digit()) {
            Ok(())
        } else {
            Err(self.invalid(field, "expected a fixed-width ASCII digit string"))
        }
    }

    fn trimmed(self, mut value: String, field: &str) -> Result<String, DatasetError> {
        if value.contains('\0') {
            return Err(self.invalid(field, "text contains a NUL character"));
        }
        value.truncate(value.trim_end().len());
        let start = value.len() - value.trim_start().len();
        value.drain(..start);
        Ok(value)
    }

    fn required(self, value: String, field: &str) -> Result<String, DatasetError> {
        let value = self.trimmed(value, field)?;
        if value.is_empty() {
            Err(self.invalid(field, "text is required"))
        } else {
            Ok(value)
        }
    }

    fn optional(self, value: String, field: &str) -> Result<Option<String>, DatasetError> {
        let value = self.trimmed(value, field)?;
        Ok((!value.is_empty()).then_some(value))
    }
}

pub(super) fn iso_date(value: &str) -> Option<NaiveDate> {
    let (year, rest) = value.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    if year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return None;
    }
    date(year, month, day)
}

fn dmy(value: &str) -> Option<NaiveDate> {
    let (day, rest) = value.split_once('/')?;
    let (month, year) = rest.split_once('/')?;
    if year.len() != 4 || day.len() > 2 || month.len() > 2 {
        return None;
    }
    date(year, month, day)
}

fn date(year: &str, month: &str, day: &str) -> Option<NaiveDate> {
    if ![year, month, day]
        .into_iter()
        .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    let year = year.parse().ok()?;
    (year > 0).then_some(())?;
    NaiveDate::from_ymd_opt(year, month.parse().ok()?, day.parse().ok()?)
}

fn decode<'a, T: Deserialize<'a>>(file: &'static str, bytes: &'a [u8]) -> Result<T, DatasetError> {
    use serde_path_to_error::Segment;
    const FIELDS: &[&str] = &[
        "format_version",
        "built_on",
        "law_coverage_through",
        "files",
        "provinces",
        "mappings",
        "wards",
        "rows",
        "bytes",
        "code",
        "name",
        "full_name",
        "type",
        "reported_ward_count",
        "parent_code",
        "parent_full_name",
        "postal_code",
        "area_km2",
        "reported_population",
        "source_citation",
        "from_code",
        "from_name",
        "from_district_name",
        "from_province_name",
        "to_code",
        "to_name",
        "scope_text",
        "from_catalog_name",
    ];
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let parsed = serde_path_to_error::deserialize(&mut deserializer).map_err(|error| {
        let mut row = None;
        let mut field = "";
        for segment in error.path() {
            match segment {
                Segment::Seq { index } if row.is_none() => row = Some(index + 1),
                Segment::Map { key } if FIELDS.contains(&key.as_str()) => field = key,
                _ => {}
            }
        }
        let detail = error.inner().to_string();
        if let Some((missing, _)) = detail
            .strip_prefix("missing field `")
            .and_then(|detail| detail.split_once('`'))
            .filter(|(key, _)| FIELDS.contains(key))
        {
            field = missing;
        }
        Location(file, row).invalid(field, "JSON does not match the VietGeo format-4 schema")
    })?;
    deserializer
        .end()
        .map_err(|_| Location(file, None).invalid("", "unexpected content after JSON document"))?;
    Ok(parsed)
}

fn decode_rows<'a, T: Deserialize<'a>>(
    file: &'static str,
    bytes: &'a [u8],
    metadata: &FileMetadata,
) -> Result<Vec<T>, DatasetError> {
    let loc = Location(file, None);
    if metadata.bytes != bytes.len() as u64 {
        return Err(loc.invalid("bytes", "manifest byte count does not match"));
    }
    let rows: Vec<T> = decode(file, bytes)?;
    if i32::try_from(rows.len()).ok() != Some(metadata.rows) {
        return Err(loc.invalid("rows", "manifest row count does not match"));
    }
    Ok(rows)
}

pub fn load_dataset(root: &Path) -> Result<NormalizedDataset, DatasetError> {
    let mut raw = Vec::with_capacity(FILES.len());
    let mut files = Vec::with_capacity(FILES.len());
    let mut digest = Sha256::new();
    digest.update(b"vietgeo-dataset-format-4\0");
    for path in FILES {
        let bytes = fs::read(root.join(path))
            .map_err(|_| Location(path, None).invalid("", "cannot read canonical file"))?;
        let sha256: [u8; 32] = Sha256::digest(&bytes).into();
        digest.update((path.len() as u16).to_be_bytes());
        digest.update(path.as_bytes());
        digest.update((bytes.len() as u64).to_be_bytes());
        digest.update(sha256);
        files.push(DatasetFile {
            path,
            bytes: bytes.len() as i64,
            rows: None,
            sha256,
        });
        raw.push(bytes);
    }
    let sha256 = digest.finalize().into();
    normalize(&raw, files, sha256).map_err(|mut error| {
        error.sha256 = Some(sha256);
        error
    })
}

fn normalize(
    raw: &[Vec<u8>],
    mut files: Vec<DatasetFile>,
    sha256: [u8; 32],
) -> Result<NormalizedDataset, DatasetError> {
    let manifest: Manifest = decode(META, &raw[0])?;
    let loc = Location(META, None);
    if manifest.format_version != FORMAT_VERSION {
        return Err(loc.invalid("format_version", "expected VietGeo dataset format 4"));
    }
    let built_on = iso_date(&manifest.built_on)
        .ok_or_else(|| loc.invalid("built_on", "expected a calendar date in YYYY-MM-DD format"))?;
    let law_coverage_through = iso_date(&manifest.law_coverage_through).ok_or_else(|| {
        loc.invalid(
            "law_coverage_through",
            "expected a calendar date in YYYY-MM-DD format",
        )
    })?;
    if law_coverage_through > built_on {
        return Err(loc.invalid("law_coverage_through", "coverage date follows build date"));
    }
    let provinces: Vec<ProvinceRow> = decode_rows(PROVINCES, &raw[1], &manifest.files.provinces)?;
    let mappings: Vec<MappingRow> = decode_rows(MAPPINGS, &raw[2], &manifest.files.mappings)?;
    let wards: Vec<WardRow<'_>> = decode_rows(WARDS, &raw[3], &manifest.files.wards)?;
    if provinces.is_empty() || wards.is_empty() {
        return Err(loc.invalid("files", "current province and ward lists must not be empty"));
    }
    for (file, count) in files[1..].iter_mut().zip([
        manifest.files.provinces.rows,
        manifest.files.mappings.rows,
        manifest.files.wards.rows,
    ]) {
        file.rows = Some(count);
    }
    let mut warnings = Vec::new();
    let mut current: Vec<_> = provinces
        .into_iter()
        .enumerate()
        .map(|(i, row)| province(i + 1, row))
        .collect::<Result<_, _>>()?;
    let provinces = index(&current, PROVINCES, "code")?;
    let mut ward_units: Vec<_> = wards
        .into_iter()
        .enumerate()
        .map(|(i, row)| ward(i + 1, row, &provinces, &mut warnings))
        .collect::<Result<_, _>>()?;
    let ward_index = index(&ward_units, WARDS, "code")?;
    let mut ward_counts: HashMap<&str, i32> = HashMap::with_capacity(provinces.len());
    for unit in &ward_units {
        let Profile::Ward { parent_code, .. } = &unit.profile else {
            unreachable!()
        };
        *ward_counts.entry(parent_code).or_default() += 1;
    }
    for unit in &current {
        if unit.profile
            != (Profile::Province {
                ward_count: *ward_counts.get(unit.code.as_str()).unwrap_or(&0),
            })
        {
            return Err(Location(PROVINCES, Some(unit.row))
                .invalid("reported_ward_count", "reported count does not match wards"));
        }
    }
    let (legacy, mappings) = claims(mappings, &provinces, &ward_index, &mut warnings)?;
    current.append(&mut ward_units);
    Ok(NormalizedDataset {
        format_version: manifest.format_version,
        built_on,
        law_coverage_through,
        sha256,
        files,
        current,
        legacy,
        mappings,
        warnings,
    })
}

fn index<'a>(
    units: &'a [CurrentUnit],
    file: &'static str,
    field: &'static str,
) -> Result<HashMap<&'a str, &'a CurrentUnit>, DatasetError> {
    let mut index = HashMap::with_capacity(units.len());
    for unit in units {
        if index.insert(unit.code.as_str(), unit).is_some() {
            return Err(
                Location(file, Some(unit.row)).invalid(field, "duplicate current unit code")
            );
        }
    }
    Ok(index)
}

fn province(row: usize, source: ProvinceRow) -> Result<CurrentUnit, DatasetError> {
    let loc = Location(PROVINCES, Some(row));
    loc.digits(&source.code, 2, "code")?;
    if source.reported_ward_count < 0 {
        return Err(loc.invalid("reported_ward_count", "ward count must be nonnegative"));
    }
    Ok(CurrentUnit {
        row,
        code: source.code,
        name: loc.required(source.name, "name")?,
        full_name: Some(loc.required(source.full_name, "full_name")?),
        type_key: loc.required(source.r#type, "type")?,
        profile: Profile::Province {
            ward_count: source.reported_ward_count,
        },
    })
}

fn area(loc: Location, raw: &RawValue) -> Result<BigDecimal, DatasetError> {
    let field = "area_km2";
    if !raw
        .get()
        .as_bytes()
        .first()
        .is_some_and(|byte| byte.is_ascii_digit() || *byte == b'-')
    {
        return Err(loc.invalid(field, "area must be a JSON number"));
    }
    let number: Number = serde_json::from_str(raw.get())
        .map_err(|_| loc.invalid(field, "area must be a JSON number"))?;
    let value: BigDecimal = number
        .as_str()
        .parse()
        .map_err(|_| loc.invalid(field, "invalid decimal area"))?;
    if !value.is_positive() {
        return Err(loc.invalid(field, "area must be positive"));
    }
    let whole_digits = i128::from(value.digits()) - i128::from(value.fractional_digit_count());
    if !(-16_382..=131_072).contains(&whole_digits) {
        return Err(loc.invalid(field, "area exceeds PostgreSQL NUMERIC limits"));
    }
    let value = value.normalized();
    if value.fractional_digit_count() > 16_383 {
        return Err(loc.invalid(
            field,
            "area exceeds PostgreSQL NUMERIC fractional precision",
        ));
    }
    Ok(value)
}

fn ward(
    row: usize,
    source: WardRow<'_>,
    provinces: &HashMap<&str, &CurrentUnit>,
    warnings: &mut Vec<Warning>,
) -> Result<CurrentUnit, DatasetError> {
    let loc = Location(WARDS, Some(row));
    loc.digits(&source.code, 5, "code")?;
    loc.digits(&source.parent_code, 2, "parent_code")?;
    loc.digits(&source.postal_code, 5, "postal_code")?;
    let parent = provinces
        .get(source.parent_code.as_str())
        .ok_or_else(|| loc.invalid("parent_code", "parent province does not exist"))?;
    if parent.full_name.as_deref() != Some(source.parent_full_name.trim()) {
        return Err(loc.invalid("parent_full_name", "parent name does not match province"));
    }
    let population = match source.reported_population {
        Population::Number(value) if value >= 0 => Some(value),
        Population::Text(value) if value.is_empty() => {
            warnings.push(Warning {
                code: "missing_population",
                file: WARDS,
                row,
            });
            None
        }
        _ => {
            return Err(loc.invalid(
                "reported_population",
                "expected a nonnegative i64 or exactly an empty string",
            ));
        }
    };
    Ok(CurrentUnit {
        row,
        code: source.code,
        name: loc.required(source.name, "name")?,
        full_name: None,
        type_key: loc.required(source.r#type, "type")?,
        profile: Profile::Ward {
            parent_code: source.parent_code,
            postal_code: source.postal_code,
            area: area(loc, source.area_km2)?,
            population,
            citation: loc.required(source.source_citation, "source_citation")?,
        },
    })
}

fn claims(
    rows: Vec<MappingRow>,
    provinces: &HashMap<&str, &CurrentUnit>,
    wards: &HashMap<&str, &CurrentUnit>,
    warnings: &mut Vec<Warning>,
) -> Result<(HashMap<LegacyKey, LegacyLabels>, Vec<MappingClaim>), DatasetError> {
    let mut legacy = HashMap::new();
    let mut claims = Vec::with_capacity(rows.len());
    for (i, source) in rows.into_iter().enumerate() {
        let row = i + 1;
        let loc = Location(MAPPINGS, Some(row));
        loc.digits(&source.to_code, 5, "to_code")?;
        loc.digits(&source.parent_code, 2, "parent_code")?;
        let target = wards
            .get(source.to_code.as_str())
            .ok_or_else(|| loc.invalid("to_code", "target ward does not exist"))?;
        let Profile::Ward { parent_code, .. } = &target.profile else {
            unreachable!()
        };
        if source.parent_code != *parent_code {
            return Err(loc.invalid("parent_code", "target province code does not match ward"));
        }
        if source.parent_full_name.trim()
            != provinces[parent_code.as_str()]
                .full_name
                .as_deref()
                .unwrap()
        {
            return Err(loc.invalid("parent_full_name", "target province name does not match"));
        }
        if source.to_name.trim() != target.name {
            return Err(loc.invalid("to_name", "target ward name does not match"));
        }
        let until = source.scope_text.strip_prefix("đến ").and_then(|value| {
            let parsed = dmy(value);
            if parsed.is_none() {
                warnings.push(Warning {
                    code: "unparsed_source_date",
                    file: MAPPINGS,
                    row,
                });
            }
            parsed
        });
        let scope = loc.trimmed(source.scope_text, "scope_text")?;
        let labels = LegacyLabels {
            name: loc.required(source.from_name, "from_name")?,
            district: loc.optional(source.from_district_name, "from_district_name")?,
            province: loc.optional(source.from_province_name, "from_province_name")?,
            alias: loc.optional(source.from_catalog_name, "from_catalog_name")?,
        };
        let origin = if source.from_code.is_empty() {
            warnings.push(Warning {
                code: "unresolved_origin",
                file: MAPPINGS,
                row,
            });
            Origin::Unresolved(labels)
        } else {
            loc.digits(&source.from_code, 5, "from_code")?;
            let key = LegacyKey {
                code: source.from_code,
                until,
            };
            match legacy.get(&key) {
                Some(previous) if previous != &labels => {
                    return Err(
                        loc.invalid("from_code", "legacy observation has inconsistent labels")
                    );
                }
                Some(_) => {}
                None => {
                    legacy.insert(
                        LegacyKey {
                            code: key.code.clone(),
                            until,
                        },
                        labels,
                    );
                }
            }
            Origin::Resolved(key)
        };
        claims.push(MappingClaim {
            row: row as i32,
            level: 2,
            origin,
            to_code: source.to_code,
            scope,
            until,
        });
    }
    let mut seen = HashSet::with_capacity(claims.len());
    let mut pairs = HashSet::new();
    for claim in &claims {
        let (level, from, labels, to, scope, _) = claim.identity(&legacy);
        if !seen.insert((level, from, labels, to, scope)) {
            return Err(Location(MAPPINGS, Some(claim.row as usize))
                .invalid("scope_text", "duplicate mapping claim"));
        }
        if let Some(from) = from
            && !pairs.insert((from, to))
        {
            warnings.push(Warning {
                code: "multiple_scope_claims",
                file: MAPPINGS,
                row: claim.row as usize,
            });
        }
    }
    Ok((legacy, claims))
}
