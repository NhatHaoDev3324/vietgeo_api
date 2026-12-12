use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ListQuery {
    pub level: Option<i16>,
    pub parent_code: Option<String>,
    #[serde(rename = "type")]
    pub type_key: Option<String>,
    pub q: Option<String>,
    pub sort: Option<String>,
    pub dataset_version: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct UnpaginatedListQuery {
    pub level: Option<i16>,
    pub parent_code: Option<String>,
    #[serde(rename = "type")]
    pub type_key: Option<String>,
    pub q: Option<String>,
    pub sort: Option<String>,
    pub dataset_version: Option<String>,
}

#[derive(Serialize)]
pub(super) struct UnitList {
    pub items: Vec<Unit>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DetailQuery {
    pub dataset_version: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChildrenQuery {
    #[serde(rename = "type")]
    pub type_key: Option<String>,
    pub q: Option<String>,
    pub sort: Option<String>,
    pub dataset_version: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Unit {
    pub level: i16,
    pub code: String,
    pub name: String,
    pub full_name: Option<String>,
    #[serde(rename = "type")]
    pub type_key: String,
    pub parent_code: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Detail {
    #[serde(flatten)]
    pub unit: Unit,
    pub profile: Profile,
}

#[derive(Serialize)]
pub(super) struct DivisionTree {
    pub provinces: Vec<ProvinceBranch>,
}

#[derive(Serialize)]
pub(super) struct ProvinceBranch {
    #[serde(flatten)]
    pub unit: Unit,
    pub wards: Vec<Unit>,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
pub(super) enum Profile {
    Province {
        reported_ward_count: i32,
    },
    Ward {
        postal_code: String,
        area_km2: String,
        reported_population: Option<i64>,
        source_citation: String,
    },
}
