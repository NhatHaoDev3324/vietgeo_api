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

const META: &str = "meta.json";
const PROVINCES: &str = "tinh.json";
const MAPPINGS: &str = "xa-cu-moi.json";
const WARDS: &str = "xa.json";
const FILES: [&str; 4] = [META, PROVINCES, MAPPINGS, WARDS];
const PROVINCE_COLS: &[&str] = &[
    "ma_tinh",
    "ten",
    "ten_day_du",
    "loai",
    "so_don_vi_cap_xa",
    "url",
];
const WARD_COLS: &[&str] = &[
    "ma_xa",
    "ten",
    "loai",
    "ma_tinh",
    "ten_tinh",
    "ma_buu_chinh",
    "dien_tich_km2",
    "quy_mo_dan_so",
    "nghi_quyet",
    "url",
];
const MAPPING_COLS: &[&str] = &[
    "ma_xa_cu",
    "ten_xa_cu",
    "quan_huyen_cu",
    "tinh_cu",
    "ma_xa_moi",
    "ten_xa_moi",
    "ma_tinh",
    "ten_tinh",
    "pham_vi",
    "ten_danh_muc_cu",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: String,
    built: String,
    law_date: String,
    license: String,
    files: ManifestFiles,
    provinces: HashMap<String, ProvinceMetadata>,
    #[serde(rename = "readme")]
    _readme: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestFiles {
    tinh: FileMetadata,
    #[serde(rename = "xa-cu-moi")]
    xa_cu_moi: FileMetadata,
    xa: FileMetadata,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileMetadata {
    rows: i32,
    #[serde(rename = "csv")]
    _csv: u64,
    json: u64,
    cols: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProvinceMetadata {
    name: String,
    code: String,
    rows: i32,
    #[serde(rename = "csv")]
    _csv: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<T> {
    nguon: String,
    giay_phep: String,
    ngay: String,
    du_lieu_den: String,
    cot: Vec<String>,
    dong: Vec<T>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProvinceRow {
    ma_tinh: String,
    ten: String,
    ten_day_du: String,
    loai: String,
    so_don_vi_cap_xa: i32,
    url: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WardRow<'a> {
    ma_xa: String,
    ten: String,
    loai: String,
    ma_tinh: String,
    ten_tinh: String,
    ma_buu_chinh: String,
    #[serde(borrow)]
    dien_tich_km2: &'a RawValue,
    quy_mo_dan_so: Population,
    nghi_quyet: String,
    url: String,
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
    ma_xa_cu: String,
    ten_xa_cu: String,
    quan_huyen_cu: String,
    tinh_cu: String,
    ma_xa_moi: String,
    ten_xa_moi: String,
    ma_tinh: String,
    ten_tinh: String,
    pham_vi: String,
    ten_danh_muc_cu: String,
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

fn dmy(value: &str, fixed_width: bool) -> Option<NaiveDate> {
    let (day, rest) = value.split_once('/')?;
    let (month, year) = rest.split_once('/')?;
    if year.len() != 4
        || day.len() > 2
        || month.len() > 2
        || (fixed_width && (day.len() != 2 || month.len() != 2))
    {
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
    let known = [
        "format",
        "built",
        "law_date",
        "license",
        "files",
        "provinces",
        "readme",
        "rows",
        "csv",
        "json",
        "cols",
        "code",
        "name",
        "nguon",
        "giay_phep",
        "ngay",
        "du_lieu_den",
        "cot",
        "dong",
    ];
    let known_field = |key: &str| {
        known.contains(&key)
            || PROVINCE_COLS.contains(&key)
            || WARD_COLS.contains(&key)
            || MAPPING_COLS.contains(&key)
    };
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let parsed = serde_path_to_error::deserialize(&mut deserializer).map_err(|error| {
        let mut row = None;
        let mut field = "";
        for segment in error.path() {
            match segment {
                Segment::Seq { index } if field == "dong" && row.is_none() => row = Some(index + 1),
                Segment::Map { key } if known_field(key) => field = key,
                _ => {}
            }
        }
        let detail = error.inner().to_string();
        if let Some((missing, _)) = detail
            .strip_prefix("missing field `")
            .and_then(|detail| detail.split_once('`'))
            .filter(|(key, _)| known_field(key))
        {
            field = missing;
        }
        Location(file, row).invalid(field, "JSON does not match the format-3 schema")
    })?;
    deserializer
        .end()
        .map_err(|_| Location(file, None).invalid("", "unexpected content after JSON document"))?;
    Ok(parsed)
}

fn envelope<'a, T: Deserialize<'a>>(
    file: &'static str,
    bytes: &'a [u8],
    metadata: &FileMetadata,
    columns: &[&str],
    manifest: &Manifest,
    source: &str,
) -> Result<Envelope<T>, DatasetError> {
    let loc = Location(file, None);
    if metadata.json != bytes.len() as u64 {
        return Err(loc.invalid("json", "manifest JSON byte count does not match"));
    }
    let mut document: Envelope<T> = decode(file, bytes)?;
    for (matches, field) in [
        (
            i32::try_from(document.dong.len()).ok() == Some(metadata.rows),
            "dong",
        ),
        (metadata.cols == columns && document.cot == columns, "cot"),
        (document.ngay == manifest.built, "ngay"),
        (document.du_lieu_den == manifest.law_date, "du_lieu_den"),
        (
            document.giay_phep.trim() == manifest.license.trim(),
            "giay_phep",
        ),
    ] {
        if !matches {
            return Err(loc.invalid(field, "wrapper does not match the manifest"));
        }
    }
    document.nguon = loc.required(document.nguon, "nguon")?;
    if !source.is_empty() && document.nguon != source {
        return Err(loc.invalid("nguon", "source differs from the other canonical wrappers"));
    }
    Ok(document)
}

pub fn load_dataset(root: &Path) -> Result<NormalizedDataset, DatasetError> {
    let mut raw = Vec::with_capacity(FILES.len());
    let mut files = Vec::with_capacity(FILES.len());
    let mut digest = Sha256::new();
    digest.update(b"vietgeo-dataset-format-3\0");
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
    if manifest.format != "3" {
        return Err(loc.invalid("format", "expected dataset format 3"));
    }
    let built_on = iso_date(&manifest.built)
        .ok_or_else(|| loc.invalid("built", "expected a calendar date in YYYY-MM-DD format"))?;
    let law_coverage_through = dmy(&manifest.law_date, true)
        .ok_or_else(|| loc.invalid("law_date", "expected a calendar date in DD/MM/YYYY format"))?;
    if law_coverage_through > built_on {
        return Err(loc.invalid("law_date", "coverage date follows build date"));
    }
    let provinces: Envelope<ProvinceRow> = envelope(
        PROVINCES,
        &raw[1],
        &manifest.files.tinh,
        PROVINCE_COLS,
        &manifest,
        "",
    )?;
    let mappings: Envelope<MappingRow> = envelope(
        MAPPINGS,
        &raw[2],
        &manifest.files.xa_cu_moi,
        MAPPING_COLS,
        &manifest,
        &provinces.nguon,
    )?;
    let wards: Envelope<WardRow<'_>> = envelope(
        WARDS,
        &raw[3],
        &manifest.files.xa,
        WARD_COLS,
        &manifest,
        &provinces.nguon,
    )?;
    if provinces.dong.is_empty() || wards.dong.is_empty() {
        return Err(loc.invalid("files", "current province and ward lists must not be empty"));
    }
    for (file, count) in files[1..].iter_mut().zip([
        manifest.files.tinh.rows,
        manifest.files.xa_cu_moi.rows,
        manifest.files.xa.rows,
    ]) {
        file.rows = Some(count);
    }
    let license = loc.required(manifest.license, "license")?;
    let source_url = provinces.nguon;
    let mut warnings = Vec::new();
    let mut current: Vec<_> = provinces
        .dong
        .into_iter()
        .enumerate()
        .map(|(i, row)| province(i + 1, row))
        .collect::<Result<_, _>>()?;
    let provinces = index(&current, PROVINCES, "ma_tinh")?;
    let mut ward_units: Vec<_> = wards
        .dong
        .into_iter()
        .enumerate()
        .map(|(i, row)| ward(i + 1, row, &provinces, &mut warnings))
        .collect::<Result<_, _>>()?;
    let manifest_codes: HashSet<_> = manifest
        .provinces
        .values()
        .map(|entry| entry.code.as_str())
        .collect();
    if manifest_codes.len() != manifest.provinces.len() || manifest_codes.len() != provinces.len() {
        return Err(loc.invalid("provinces", "manifest provinces are not bijective by code"));
    }
    for entry in manifest.provinces.values() {
        if !provinces.get(entry.code.as_str()).is_some_and(|unit| {
            unit.name == entry.name.trim()
                && unit.profile
                    == Profile::Province {
                        ward_count: entry.rows,
                    }
        }) {
            return Err(loc.invalid(
                "provinces",
                "manifest code, name or ward count does not match province",
            ));
        }
    }
    let ward_index = index(&ward_units, WARDS, "ma_xa")?;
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
                .invalid("so_don_vi_cap_xa", "reported count does not match wards"));
        }
    }
    let (legacy, mappings) = claims(mappings.dong, &provinces, &ward_index, &mut warnings)?;
    current.append(&mut ward_units);
    Ok(NormalizedDataset {
        format_version: manifest.format,
        source_url,
        license,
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
    loc.digits(&source.ma_tinh, 2, "ma_tinh")?;
    if source.so_don_vi_cap_xa < 0 {
        return Err(loc.invalid("so_don_vi_cap_xa", "ward count must be nonnegative"));
    }
    Ok(CurrentUnit {
        row,
        code: source.ma_tinh,
        name: loc.required(source.ten, "ten")?,
        full_name: Some(loc.required(source.ten_day_du, "ten_day_du")?),
        type_key: loc.required(source.loai, "loai")?,
        url: loc.required(source.url, "url")?,
        profile: Profile::Province {
            ward_count: source.so_don_vi_cap_xa,
        },
    })
}

fn area(loc: Location, raw: &RawValue) -> Result<BigDecimal, DatasetError> {
    let field = "dien_tich_km2";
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
    loc.digits(&source.ma_xa, 5, "ma_xa")?;
    loc.digits(&source.ma_tinh, 2, "ma_tinh")?;
    loc.digits(&source.ma_buu_chinh, 5, "ma_buu_chinh")?;
    let parent = provinces
        .get(source.ma_tinh.as_str())
        .ok_or_else(|| loc.invalid("ma_tinh", "parent province does not exist"))?;
    if parent.full_name.as_deref() != Some(source.ten_tinh.trim()) {
        return Err(loc.invalid("ten_tinh", "parent name does not match province"));
    }
    let population = match source.quy_mo_dan_so {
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
                "quy_mo_dan_so",
                "expected a nonnegative i64 or exactly an empty string",
            ));
        }
    };
    Ok(CurrentUnit {
        row,
        code: source.ma_xa,
        name: loc.required(source.ten, "ten")?,
        full_name: None,
        type_key: loc.required(source.loai, "loai")?,
        url: loc.required(source.url, "url")?,
        profile: Profile::Ward {
            parent_code: source.ma_tinh,
            postal_code: source.ma_buu_chinh,
            area: area(loc, source.dien_tich_km2)?,
            population,
            citation: loc.required(source.nghi_quyet, "nghi_quyet")?,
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
        loc.digits(&source.ma_xa_moi, 5, "ma_xa_moi")?;
        loc.digits(&source.ma_tinh, 2, "ma_tinh")?;
        let target = wards
            .get(source.ma_xa_moi.as_str())
            .ok_or_else(|| loc.invalid("ma_xa_moi", "target ward does not exist"))?;
        let Profile::Ward { parent_code, .. } = &target.profile else {
            unreachable!()
        };
        if source.ma_tinh != *parent_code {
            return Err(loc.invalid("ma_tinh", "target province code does not match ward"));
        }
        if source.ten_tinh.trim()
            != provinces[parent_code.as_str()]
                .full_name
                .as_deref()
                .unwrap()
        {
            return Err(loc.invalid("ten_tinh", "target province name does not match"));
        }
        if source.ten_xa_moi.trim() != target.name {
            return Err(loc.invalid("ten_xa_moi", "target ward name does not match"));
        }
        let until = source.pham_vi.strip_prefix("đến ").and_then(|value| {
            let parsed = dmy(value, false);
            if parsed.is_none() {
                warnings.push(Warning {
                    code: "unparsed_source_date",
                    file: MAPPINGS,
                    row,
                });
            }
            parsed
        });
        let scope = loc.trimmed(source.pham_vi, "pham_vi")?;
        let labels = LegacyLabels {
            name: loc.required(source.ten_xa_cu, "ten_xa_cu")?,
            district: loc.optional(source.quan_huyen_cu, "quan_huyen_cu")?,
            province: loc.optional(source.tinh_cu, "tinh_cu")?,
            alias: loc.optional(source.ten_danh_muc_cu, "ten_danh_muc_cu")?,
        };
        let origin = if source.ma_xa_cu.is_empty() {
            warnings.push(Warning {
                code: "unresolved_origin",
                file: MAPPINGS,
                row,
            });
            Origin::Unresolved(labels)
        } else {
            loc.digits(&source.ma_xa_cu, 5, "ma_xa_cu")?;
            let key = LegacyKey {
                code: source.ma_xa_cu,
                until,
            };
            match legacy.get(&key) {
                Some(previous) if previous != &labels => {
                    return Err(
                        loc.invalid("ma_xa_cu", "legacy observation has inconsistent labels")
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
            to_code: source.ma_xa_moi,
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
                .invalid("pham_vi", "duplicate mapping claim"));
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
