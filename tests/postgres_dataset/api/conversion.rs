use serde_json::{Value, json};

use super::{
    Client,
    unit_checks::{assert_field_error, assert_unit, find},
};

const OLD_TO_NEW: &str = "/api/cv/old-to-new";
const NEW_TO_OLD: &str = "/api/cv/new-to-old";

pub(super) async fn check_unavailable(client: &mut Client) {
    for path in [OLD_TO_NEW, NEW_TO_OLD] {
        client
            .post_error(
                path,
                r#"{"province_code":"01","ward_code":"00008"}"#,
                503,
                "DATASET_UNAVAILABLE",
            )
            .await;
    }
}

pub(super) async fn check_fixture(client: &mut Client) {
    let unmapped = client
        .post_basic(
            OLD_TO_NEW,
            json!({"province_code":"00", "district_code":"000", "ward_code":"00000"}),
            "no_mapping",
        )
        .await;
    assert!(unmapped.is_empty());

    // The fixture reuses a real code under the same parent, but not its anchored identity.
    let drifted = client
        .post_basic(
            NEW_TO_OLD,
            json!({"province_code":"01", "ward_code":"00008"}),
            "incomplete",
        )
        .await;
    assert!(drifted.is_empty());
}

pub(super) async fn check_catalogs(
    client: &mut Client,
    v1: &[Vec<Value>; 3],
    v2: &[Vec<Value>; 2],
) {
    check_one_to_one(client, v1, v2).await;
    check_hanoi(client, v1, v2).await;
    check_presentation(client, v2).await;

    let district = client
        .post_basic(
            OLD_TO_NEW,
            json!({"province_code":"01", "district_code":"001"}),
            "no_mapping",
        )
        .await;
    assert!(district.is_empty());

    // Kim Chung has unresolved evidence, unlike an ordinary district with no evidence.
    let unresolved = client
        .post_basic(
            OLD_TO_NEW,
            json!({"province_code":"34", "ward_code":"12664"}),
            "incomplete",
        )
        .await;
    assert!(unresolved.is_empty());

    // Kim Đông includes uncoded coastal land as well as the two verified predecessor communes.
    let partial = client
        .post_basic(
            NEW_TO_OLD,
            json!({"province_code":"37", "ward_code":"14698"}),
            "incomplete",
        )
        .await;
    assert_eq!(partial.len(), 2, "{partial:?}");
    for code in ["14695", "14698"] {
        assert_address(
            target_for(&partial, "ward", code),
            find(&v1[0], "37"),
            Some(find(&v1[1], "376")),
            Some(find(&v1[2], code)),
        );
    }

    check_invalid_requests(client).await;
}

async fn check_presentation(client: &mut Client, v2: &[Vec<Value>; 2]) {
    let ca_mau = json!({"province_code":"96","ward_code":"32092"});
    let [basic]: [Value; 1] = client
        .post_basic(OLD_TO_NEW, ca_mau, "mapped")
        .await
        .try_into()
        .expect("Hồ Thị Kỷ has one successor");
    assert_address(
        &basic,
        find(&v2[0], "96"),
        None,
        Some(find(&v2[1], "32092")),
    );

    let split = json!({"province_code":"01","ward_code":"00016"});
    let basic_en = client
        .post_basic(&format!("{OLD_TO_NEW}?local=en"), split, "mapped")
        .await;
    assert_eq!(basic_en.len(), 2);
    assert_eq!(basic_en[0]["province"]["full_name"], "Ha Noi City");
    assert_eq!(basic_en[0]["ward"]["full_name"], "Ba Dinh Ward");
    assert_eq!(basic_en[1]["ward"]["full_name"], "Ngoc Ha Ward");

    let ba_dinh = json!({"province_code":"01","ward_code":"00004"});
    let basic = client
        .post_basic(&format!("{NEW_TO_OLD}?local=en"), ba_dinh.clone(), "mapped")
        .await;
    assert_eq!(basic.len(), 10);
    assert_eq!(basic[0]["ward"]["full_name"], "Truc Bach Ward");
    assert_eq!(basic[0]["ward"]["type"], "Ward");
    assert_eq!(basic[0]["district"]["name"], "Ba Dinh");

    let basic_vn = client
        .post_basic(&format!("{NEW_TO_OLD}?local=vn"), ba_dinh, "mapped")
        .await;
    assert_eq!(
        basic_vn[0],
        json!({
            "province":{"code":"01","name":"Hà Nội","full_name":"Thành phố Hà Nội","type":"Thành phố","slug":"ha-noi"},
            "district":{"code":"001","name":"Ba Đình","full_name":"Quận Ba Đình","type":"Quận","slug":"ba-dinh"},
            "ward":{"code":"00004","name":"Trúc Bạch","full_name":"Phường Trúc Bạch","type":"Phường","slug":"truc-bach"}
        })
    );

    let none = client
        .post_basic(
            OLD_TO_NEW,
            json!({"province_code":"01","district_code":"001"}),
            "no_mapping",
        )
        .await;
    assert!(none.is_empty());
    let partial = client
        .post_basic(
            NEW_TO_OLD,
            json!({"province_code":"37","ward_code":"14698"}),
            "incomplete",
        )
        .await;
    assert_eq!(
        partial
            .iter()
            .map(|address| address["ward"]["code"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["14695", "14698"]
    );

    for (route, body) in [
        (OLD_TO_NEW, r#"{"province_code":"01","ward_code":"00016"}"#),
        (NEW_TO_OLD, r#"{"province_code":"01","ward_code":"00004"}"#),
    ] {
        for query in ["local=EN", "local="] {
            let errors = client
                .post_error(&format!("{route}?{query}"), body, 422, "VALIDATION_ERROR")
                .await;
            assert_eq!(errors["local"], json!(["Use vn or en"]));
        }
        for query in ["local=en&local=vn", "format=basic", "locale=en"] {
            client
                .post_error(&format!("{route}?{query}"), body, 400, "BAD_REQUEST")
                .await;
        }
        client
            .post_error(
                &format!("{route}?local=en"),
                r#"{"province_code":"01","ward_code":"00000"}"#,
                404,
                "NOT_FOUND",
            )
            .await;
        client.error(route, 405, "METHOD_NOT_ALLOWED").await;
    }
}

async fn check_one_to_one(client: &mut Client, v1: &[Vec<Value>; 3], v2: &[Vec<Value>; 2]) {
    for (province, district, ward, successor) in [
        ("12", "107", Some("03451"), "03451"), // Mù Cả
        ("66", "647", Some("24235"), "24235"), // Krông Na → Buôn Đôn
        ("48", "498", None, "20333"),          // Huyện Hoàng Sa → Đặc khu Hoàng Sa
    ] {
        let mut old_body = json!({"province_code": province, "district_code": district});
        if let Some(ward) = ward {
            old_body["ward_code"] = json!(ward);
        }
        let forward = client.post_basic(OLD_TO_NEW, old_body, "mapped").await;
        let reverse = client
            .post_basic(
                NEW_TO_OLD,
                json!({"province_code":province, "ward_code":successor}),
                "mapped",
            )
            .await;
        let [forward_target] = forward.as_slice() else {
            panic!("expected one successor: {forward:?}");
        };
        let [reverse_target] = reverse.as_slice() else {
            panic!("expected one predecessor: {reverse:?}");
        };
        assert_address(
            forward_target,
            find(&v2[0], province),
            None,
            Some(find(&v2[1], successor)),
        );
        assert_address(
            reverse_target,
            find(&v1[0], province),
            Some(find(&v1[1], district)),
            ward.map(|code| find(&v1[2], code)),
        );
    }

    let province_targets = client
        .post_basic(OLD_TO_NEW, json!({"province_code":"12"}), "mapped")
        .await;
    let [target] = province_targets.as_slice() else {
        panic!("expected one province successor: {province_targets:?}");
    };
    assert_address(target, find(&v2[0], "12"), None, None);
}

async fn check_hanoi(client: &mut Client, v1: &[Vec<Value>; 3], v2: &[Vec<Value>; 2]) {
    let old_province = find(&v1[0], "01");
    let predecessors = client
        .post_basic(
            NEW_TO_OLD,
            json!({"province_code":"01", "ward_code":"00004"}),
            "mapped",
        )
        .await;
    // Nghị quyết 1656/NQ-UBTVQH15, Điều 1 khoản 3: two whole wards and eight partial contributions.
    let contributors = [
        ("00004", "001"), // Trúc Bạch (whole)
        ("00013", "001"), // Quán Thánh (whole)
        ("00016", "001"), // Ngọc Hà (partial)
        ("00019", "001"), // Điện Biên (partial)
        ("00022", "001"), // Đội Cấn (partial)
        ("00028", "001"), // Kim Mã (partial)
        ("00040", "002"), // Đồng Xuân (partial)
        ("00055", "002"), // Cửa Đông (partial)
        ("00073", "002"), // Cửa Nam (partial)
        ("00112", "003"), // Thụy Khuê (land only)
    ];
    assert_eq!(predecessors.len(), contributors.len(), "{predecessors:?}");
    for (code, district) in contributors {
        assert_address(
            target_for(&predecessors, "ward", code),
            old_province,
            Some(find(&v1[1], district)),
            Some(find(&v1[2], code)),
        );
    }
    // Whole predecessors map forward to Ba Đình as their sole successor.
    for code in ["00004", "00013"] {
        let forward = client
            .post_basic(
                OLD_TO_NEW,
                json!({"province_code":"01", "ward_code":code}),
                "mapped",
            )
            .await;
        let [successor] = forward.as_slice() else {
            panic!("expected Ba Đình as the sole successor: {forward:?}");
        };
        assert_address(
            successor,
            find(&v2[0], "01"),
            None,
            Some(find(&v2[1], "00004")),
        );
    }

    // Khoản 3 takes part of the old Ngọc Hà; khoản 4 assigns the rest to the new Ngọc Hà.
    let successors = client
        .post_basic(
            OLD_TO_NEW,
            json!({"province_code":"01", "ward_code":"00016"}),
            "mapped",
        )
        .await;
    assert_eq!(successors.len(), 2, "{successors:?}");
    let _to_ba_dinh = target_for(&successors, "ward", "00004");
    let _to_ngoc_ha = target_for(&successors, "ward", "00008");

    let from_ngoc_ha = client
        .post_basic(
            NEW_TO_OLD,
            json!({"province_code":"01", "ward_code":"00008"}),
            "mapped",
        )
        .await;
    assert!(target_for(&from_ngoc_ha, "ward", "00016").is_object());
}

fn target_for<'a>(targets: &'a [Value], level: &str, code: &str) -> &'a Value {
    targets
        .iter()
        .find(|target| target[level]["code"] == code)
        .unwrap_or_else(|| panic!("missing {level} {code} in {targets:?}"))
}

fn assert_address(
    address: &Value,
    province: &Value,
    district: Option<&Value>,
    ward: Option<&Value>,
) {
    assert_eq!(
        address.as_object().unwrap().len(),
        1 + usize::from(district.is_some()) + usize::from(ward.is_some()),
        "{address}"
    );
    for (level, expected) in [
        ("province", Some(province)),
        ("district", district),
        ("ward", ward),
    ] {
        if let Some(expected) = expected {
            assert_unit(&address[level], expected, None);
        } else {
            assert!(address.get(level).is_none(), "{address}");
        }
    }
}

async fn check_invalid_requests(client: &mut Client) {
    for (path, payload, field) in [
        (OLD_TO_NEW, r#"{"district_code":"001"}"#, "province_code"),
        (OLD_TO_NEW, r#"{"province_code":"1"}"#, "province_code"),
        (OLD_TO_NEW, r#"{"province_code":"０１"}"#, "province_code"),
        (
            OLD_TO_NEW,
            r#"{"province_code":"01","district_code":"01","ward_code":"00016"}"#,
            "district_code",
        ),
        (
            OLD_TO_NEW,
            r#"{"province_code":"01","ward_code":"0016"}"#,
            "ward_code",
        ),
        (
            OLD_TO_NEW,
            r#"{"province_code":"04","district_code":"001"}"#,
            "district_code",
        ),
        (
            OLD_TO_NEW,
            r#"{"province_code":"01","district_code":"002","ward_code":"00016"}"#,
            "ward_code",
        ),
        (
            OLD_TO_NEW,
            r#"{"province_code":"04","ward_code":"00016"}"#,
            "ward_code",
        ),
        (NEW_TO_OLD, r#"{"ward_code":"00004"}"#, "province_code"),
        (NEW_TO_OLD, r#"{"province_code":"01"}"#, "ward_code"),
        (
            NEW_TO_OLD,
            r#"{"province_code":"001","ward_code":"00004"}"#,
            "province_code",
        ),
        (
            NEW_TO_OLD,
            r#"{"province_code":"01","ward_code":"000a4"}"#,
            "ward_code",
        ),
        (
            NEW_TO_OLD,
            r#"{"province_code":"12","ward_code":"00004"}"#,
            "ward_code",
        ),
    ] {
        let errors = client
            .post_error(path, payload, 422, "VALIDATION_ERROR")
            .await;
        assert_field_error(path, field, &errors);
    }
    for (path, payload) in [
        (
            OLD_TO_NEW,
            r#"{"province_code":"99","district_code":"001"}"#,
        ),
        (
            OLD_TO_NEW,
            r#"{"province_code":"01","district_code":"999","ward_code":"00016"}"#,
        ),
        // The missing ward takes precedence over the existing district's wrong province.
        (
            OLD_TO_NEW,
            r#"{"province_code":"04","district_code":"001","ward_code":"00000"}"#,
        ),
        (NEW_TO_OLD, r#"{"province_code":"99","ward_code":"00004"}"#),
        (NEW_TO_OLD, r#"{"province_code":"01","ward_code":"00000"}"#),
    ] {
        client.post_error(path, payload, 404, "NOT_FOUND").await;
    }
    for (path, payload) in [
        (OLD_TO_NEW, r#"{"province_code":"01","name":"Hà Nội"}"#),
        (
            NEW_TO_OLD,
            r#"{"province_code":"01","ward_code":"00004","district_code":"001"}"#,
        ),
    ] {
        assert!(
            client
                .post_error(path, payload, 422, "VALIDATION_ERROR")
                .await
                .is_null(),
            "{path}: unknown JSON fields must be rejected by the extractor"
        );
    }
    client.post_error(OLD_TO_NEW, "{", 400, "BAD_REQUEST").await;
}
