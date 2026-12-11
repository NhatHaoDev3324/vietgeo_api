use bigdecimal::BigDecimal;
use chrono::NaiveDate;
use serde::Serialize;
use std::{collections::HashMap, fmt, path::PathBuf};

pub(crate) const SOURCE_REPOSITORY: &str =
    "https://github.com/HuyChuong/vietnam-administrative-units";
pub(crate) const ATTRIBUTION: &str = "Địa Chỉ Việt (diachiviet.com), dữ liệu mở đơn vị hành chính, CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/). VietGeo chuẩn hóa dữ liệu khi nhập PostgreSQL.";

pub struct NormalizedDataset {
    pub(crate) format_version: String,
    pub(crate) source_url: String,
    pub(crate) license: String,
    pub(crate) built_on: NaiveDate,
    pub(crate) law_coverage_through: NaiveDate,
    pub(crate) sha256: [u8; 32],
    pub(crate) files: Vec<DatasetFile>,
    pub(crate) current: Vec<CurrentUnit>,
    pub(crate) legacy: HashMap<LegacyKey, LegacyLabels>,
    pub(crate) mappings: Vec<MappingClaim>,
    pub(crate) warnings: Vec<Warning>,
}

pub(crate) struct DatasetFile {
    pub path: &'static str,
    pub bytes: i64,
    pub rows: Option<i32>,
    pub sha256: [u8; 32],
}

pub(crate) struct CurrentUnit {
    pub code: String,
    pub name: String,
    pub full_name: Option<String>,
    pub type_key: String,
    pub url: String,
    pub profile: Profile,
    pub row: usize,
}

impl CurrentUnit {
    pub fn level(&self) -> i16 {
        match self.profile {
            Profile::Province { .. } => 1,
            Profile::Ward { .. } => 2,
        }
    }

    pub fn same_payload(&self, other: &Self) -> bool {
        self.name == other.name
            && self.full_name == other.full_name
            && self.type_key == other.type_key
            && self.url == other.url
            && self.profile == other.profile
    }
}

#[derive(PartialEq, Eq)]
pub(crate) enum Profile {
    Province {
        ward_count: i32,
    },
    Ward {
        parent_code: String,
        postal_code: String,
        area: BigDecimal,
        population: Option<i64>,
        citation: String,
    },
}

#[derive(Hash, PartialEq, Eq)]
pub(crate) struct LegacyKey {
    pub code: String,
    pub until: Option<NaiveDate>,
}

#[derive(Hash, PartialEq, Eq)]
pub(crate) struct LegacyLabels {
    pub name: String,
    pub district: Option<String>,
    pub province: Option<String>,
    pub alias: Option<String>,
}

pub(crate) struct MappingClaim {
    pub row: i32,
    pub level: i16,
    pub origin: Origin,
    pub to_code: String,
    pub scope: String,
    pub until: Option<NaiveDate>,
}

pub(crate) enum Origin {
    Resolved(LegacyKey),
    Unresolved(LegacyLabels),
}

pub(crate) struct MappingKey {
    pub level: i16,
    pub from: Option<LegacyKey>,
    pub labels: LegacyLabels,
    pub to_code: String,
    pub scope: String,
    pub until: Option<NaiveDate>,
}

pub(super) type ClaimIdentity<'a> = (
    i16,
    Option<&'a LegacyKey>,
    &'a LegacyLabels,
    &'a str,
    &'a str,
    Option<NaiveDate>,
);

impl MappingKey {
    pub(crate) fn identity(&self) -> ClaimIdentity<'_> {
        (
            self.level,
            self.from.as_ref(),
            &self.labels,
            &self.to_code,
            &self.scope,
            self.until,
        )
    }
}

impl MappingClaim {
    pub(crate) fn identity<'a>(
        &'a self,
        legacy: &'a HashMap<LegacyKey, LegacyLabels>,
    ) -> ClaimIdentity<'a> {
        let (from, labels) = match &self.origin {
            Origin::Resolved(key) => (Some(key), &legacy[key]),
            Origin::Unresolved(labels) => (None, labels),
        };
        (
            self.level,
            from,
            labels,
            &self.to_code,
            &self.scope,
            self.until,
        )
    }
}

#[derive(Serialize)]
pub(crate) struct Warning {
    pub code: &'static str,
    pub file: &'static str,
    pub row: usize,
}

#[derive(Debug, Serialize)]
pub struct DatasetError {
    pub code: &'static str,
    message: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    row: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sqlstate: Option<String>,
    #[serde(skip)]
    pub(crate) sha256: Option<[u8; 32]>,
}

impl DatasetError {
    pub(crate) fn new(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            file: None,
            row: None,
            field: None,
            sqlstate: None,
            sha256: None,
        }
    }

    pub(crate) fn input(
        file: &'static str,
        row: Option<usize>,
        field: impl Into<String>,
        message: &'static str,
    ) -> Self {
        Self {
            file: Some(file),
            row,
            field: Some(field.into()).filter(|field| !field.is_empty()),
            ..Self::new("invalid_input", message)
        }
    }

    pub(crate) fn database(error: &sqlx::Error) -> Self {
        let sqlstate = error
            .as_database_error()
            .and_then(|error| error.code())
            .map(|code| code.into_owned());
        Self {
            sqlstate,
            ..Self::new("database_error", "PostgreSQL operation failed")
        }
    }
}

impl fmt::Display for DatasetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)?;
        if let Some(file) = self.file {
            write!(f, " ({file}")?;
        }
        if let Some(row) = self.row {
            write!(f, ", row {row}")?;
        }
        if let Some(field) = &self.field {
            write!(f, ", {field}")?;
        }
        if self.file.is_some() {
            f.write_str(")")?;
        }
        if let Some(state) = &self.sqlstate {
            write!(f, " (SQLSTATE {state})")?;
        }
        Ok(())
    }
}

impl std::error::Error for DatasetError {}

impl From<sqlx::Error> for DatasetError {
    fn from(error: sqlx::Error) -> Self {
        Self::database(&error)
    }
}

pub struct ImportOptions {
    pub data: PathBuf,
    pub version: String,
    pub effective: Option<Effective>,
}

pub struct ApplyExpectations {
    pub active: Option<String>,
    pub sha256: [u8; 32],
}

pub struct Effective {
    pub on: NaiveDate,
    pub source: String,
}

impl Effective {
    pub fn parse_date(value: &str) -> Option<NaiveDate> {
        super::input::iso_date(value)
    }
}

#[derive(Default, Serialize)]
pub(crate) struct Counts {
    pub added: i32,
    pub changed: i32,
    pub absent: i32,
    pub unchanged: i32,
}

#[derive(Default, Serialize)]
pub(crate) struct MappingCounts {
    pub added: usize,
    pub absent: usize,
    pub resolved: usize,
    pub unresolved: usize,
}

#[derive(Serialize)]
pub struct UnitDiff {
    pub level: i16,
    pub code: String,
    pub kind: &'static str,
}

#[derive(Serialize)]
pub(crate) struct ReportMetadata {
    pub built_on: String,
    pub law_coverage_through: String,
    pub effective_on: Option<String>,
    pub effective_source_url: Option<String>,
}

#[derive(Serialize)]
pub struct ImportReport {
    pub status: &'static str,
    pub(crate) version: String,
    pub(crate) base_version: Option<String>,
    pub(crate) sha256: Option<String>,
    pub(crate) counts: Counts,
    pub(crate) unit_diffs: Vec<UnitDiff>,
    pub(crate) mapping_counts: MappingCounts,
    pub(crate) warnings: Vec<Warning>,
    pub(crate) metadata: Option<ReportMetadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<DatasetError>,
}

impl ImportReport {
    pub(crate) fn new(options: &ImportOptions) -> Self {
        Self {
            status: "planned",
            version: options.version.clone(),
            base_version: None,
            sha256: None,
            counts: Counts::default(),
            unit_diffs: Vec::new(),
            mapping_counts: MappingCounts::default(),
            warnings: Vec::new(),
            metadata: None,
            error: None,
        }
    }

    pub(crate) fn describe(&mut self, data: &mut NormalizedDataset, effective: Option<&Effective>) {
        self.sha256 = Some(sha256_hex(&data.sha256));
        self.warnings = std::mem::take(&mut data.warnings);
        self.warnings
            .sort_unstable_by_key(|warning| (warning.file, warning.row, warning.code));
        self.metadata = Some(ReportMetadata {
            built_on: data.built_on.to_string(),
            law_coverage_through: data.law_coverage_through.to_string(),
            effective_on: effective.map(|value| value.on.to_string()),
            effective_source_url: effective.map(|value| value.source.clone()),
        });
        self.mapping_counts.resolved = data
            .mappings
            .iter()
            .filter(|claim| matches!(claim.origin, Origin::Resolved(_)))
            .count();
        self.mapping_counts.unresolved = data.mappings.len() - self.mapping_counts.resolved;
    }

    pub(crate) fn fail(&mut self, error: DatasetError) {
        if let Some(sha256) = &error.sha256 {
            self.sha256 = Some(sha256_hex(sha256));
        }
        self.status = "failed";
        self.error = Some(error);
    }
}

fn sha256_hex(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut hex = String::with_capacity(64);
    for &byte in bytes {
        hex.push(char::from(HEX[usize::from(byte >> 4)]));
        hex.push(char::from(HEX[usize::from(byte & 15)]));
    }
    hex
}
