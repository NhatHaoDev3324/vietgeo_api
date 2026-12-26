use vietgeo::{
    ConversionStatus, Locale, NewAddressRequest, OldAddressRequest, VietGeoError, VietGeoV1,
    VietGeoV2,
};

#[test]
fn complete_catalogs_and_localized_flat_provinces() {
    let old = VietGeoV1::tree(None);
    let districts: Vec<_> = old.iter().flat_map(|p| &p.districts).collect();
    let current = VietGeoV2::tree(None);
    assert_eq!((old.len(), districts.len()), (63, 696));
    assert_eq!(
        districts.iter().map(|d| d.wards.len()).sum::<usize>(),
        10035
    );
    assert_eq!(current.len(), 34);
    assert_eq!(current.iter().map(|p| p.wards.len()).sum::<usize>(), 3321);
    assert_eq!(
        VietGeoV1::get_province(None)[0].full_name,
        "Thành phố Hà Nội"
    );
    let hanoi = &VietGeoV2::get_province(Some(Locale::En))[0];
    assert_eq!(
        (
            &*hanoi.code,
            &*hanoi.name,
            &*hanoi.full_name,
            &*hanoi.type_label,
            &*hanoi.slug
        ),
        (
            "01",
            "Ha Noi",
            "Ha Noi City",
            "Centrally Governed City",
            "ha-noi"
        )
    );
}

#[test]
fn children_distinguish_missing_parents_and_merge_matching_slugs() {
    assert_eq!(
        VietGeoV1::get_district("ha-noi", None).unwrap()[0].code,
        "001"
    );
    assert_eq!(
        VietGeoV1::get_ward("1", None).unwrap(),
        VietGeoV1::get_ward("760", None).unwrap()
    );
    assert!(
        VietGeoV1::get_ward("bach-long-vi", None)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        VietGeoV2::get_ward("ha-noi", Some(Locale::En)).unwrap()[0].full_name,
        "Ba Dinh Ward"
    );
    assert!(matches!(
        VietGeoV1::get_ward("999", None),
        Err(VietGeoError::NotFound { .. })
    ));
    assert!(matches!(
        VietGeoV2::get_ward("1", None),
        Err(VietGeoError::Validation { field: "code", .. })
    ));
    assert!(matches!(
        VietGeoV2::get_ward("ha-noi\n", None),
        Err(VietGeoError::Validation { field: "code", .. })
    ));
    let merged = VietGeoV1::get_ward("chau-thanh", None).unwrap();
    assert!(merged.windows(2).all(|pair| pair[0].code < pair[1].code));
    for parent in ["708", "942"] {
        assert!(merged.contains(&VietGeoV1::get_ward(parent, None).unwrap()[0]));
    }
}

#[test]
fn paths_keep_parent_codes_and_only_accept_codes() {
    assert_eq!(
        VietGeoV1::get_district_path("001", None)
            .unwrap()
            .province
            .code,
        "01"
    );
    let old = VietGeoV1::get_ward_path("00016", None).unwrap();
    assert_eq!(old.district.code, "001");
    assert_eq!(old.ward.name, "Ngọc Hà");
    assert_eq!(
        VietGeoV2::get_ward_path("00004", None)
            .unwrap()
            .province
            .code,
        "01"
    );
    assert!(matches!(
        VietGeoV2::get_ward_path("ba-dinh", None),
        Err(VietGeoError::Validation { field: "code", .. })
    ));
}

fn old(province: &str, district: Option<&str>, ward: Option<&str>) -> OldAddressRequest {
    OldAddressRequest {
        province_code: province.into(),
        district_code: district.map(str::to_owned),
        ward_code: ward.map(str::to_owned),
    }
}

fn current(province: &str, ward: &str) -> NewAddressRequest {
    NewAddressRequest {
        province_code: province.into(),
        ward_code: ward.into(),
    }
}

#[test]
fn conversion_preserves_split_targets_and_reverse_hierarchy() {
    let result = VietGeoV1::convert_v1_to_v2(&old("01", None, Some("00016")), None).unwrap();
    assert_eq!(result.status, ConversionStatus::Mapped);
    assert_eq!(
        result
            .targets
            .iter()
            .map(|a| a.ward.as_ref().unwrap().code.as_str())
            .collect::<Vec<_>>(),
        ["00004", "00008"]
    );
    let reverse = VietGeoV2::convert_v2_to_v1(&current("01", "00004"), Some(Locale::En)).unwrap();
    assert!(
        reverse
            .targets
            .iter()
            .any(|a| a.district.as_ref().unwrap().code == "001"
                && a.ward.as_ref().unwrap().name == "Truc Bach")
    );
}

#[test]
fn conversion_keeps_gaps_and_does_not_infer_district_mappings() {
    let no_mapping = VietGeoV1::convert_v1_to_v2(&old("01", Some("001"), None), None).unwrap();
    assert_eq!(no_mapping.status, ConversionStatus::NoMapping);
    assert!(no_mapping.targets.is_empty());
    let mapped_province = VietGeoV1::convert_v1_to_v2(&old("01", None, None), None).unwrap();
    assert_eq!(mapped_province.targets[0].province.code, "01");
    assert!(mapped_province.targets[0].ward.is_none());
    let special = VietGeoV1::convert_v1_to_v2(&old("31", Some("318"), None), None).unwrap();
    assert_eq!(special.targets[0].ward.as_ref().unwrap().code, "11948");
    let partial = VietGeoV2::convert_v2_to_v1(&current("37", "14698"), None).unwrap();
    assert_eq!(partial.status, ConversionStatus::Incomplete);
}

#[test]
fn request_serialization_omits_absent_optional_codes() {
    let request = old("01", None, None);
    assert_eq!(
        serde_json::to_value(request).unwrap(),
        serde_json::json!({"province_code": "01"})
    );
}

#[test]
fn conversion_rejects_invalid_missing_and_mismatched_address_codes() {
    assert!(matches!(
        VietGeoV1::convert_v1_to_v2(&old("01", Some("002"), Some("00016")), None),
        Err(VietGeoError::Validation {
            field: "ward_code",
            ..
        })
    ));
    assert!(matches!(
        VietGeoV2::convert_v2_to_v1(&current("96", "00004"), None),
        Err(VietGeoError::Validation {
            field: "ward_code",
            ..
        })
    ));
    assert!(matches!(
        VietGeoV1::convert_v1_to_v2(&old("01", Some("999"), Some("00016")), None),
        Err(VietGeoError::NotFound { .. })
    ));
    assert!(matches!(
        VietGeoV1::convert_v1_to_v2(&old("０１", None, None), None),
        Err(VietGeoError::Validation {
            field: "province_code",
            ..
        })
    ));
}
