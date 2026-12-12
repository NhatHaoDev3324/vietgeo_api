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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NoQuery {}

#[derive(Deserialize, Serialize)]
pub(super) struct UnitList {
    pub items: Vec<Unit>,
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
pub(super) struct HistoricalTree {
    pub provinces: Vec<HistoricalProvince>,
}

#[derive(Serialize)]
pub(super) struct HistoricalProvince {
    #[serde(flatten)]
    pub unit: Unit,
    pub districts: Vec<DistrictBranch>,
}

#[derive(Serialize)]
pub(super) struct DistrictBranch {
    #[serde(flatten)]
    pub unit: Unit,
    pub wards: Vec<Unit>,
}

#[derive(Serialize)]
pub(super) struct CurrentTree {
    pub provinces: Vec<CurrentProvince>,
}

#[derive(Serialize)]
pub(super) struct CurrentProvince {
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
