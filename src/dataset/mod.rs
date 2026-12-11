pub(crate) mod diff;
mod import;
pub mod input;
pub(crate) mod models;

pub fn is_version_key(value: &str) -> bool {
    (1..=96).contains(&value.len())
        && value != "none"
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

pub use import::{apply, plan};
pub use models::{
    ApplyExpectations, DatasetError, Effective, ImportOptions, ImportReport, NormalizedDataset,
    UnitDiff,
};
