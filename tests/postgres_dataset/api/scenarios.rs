use super::{
    Client,
    unit_checks::{assert_unit, assert_units, expected_slug, find},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

use crate::suite::harness::code;

pub(super) async fn check_trees(client: &mut Client, v1: &[Vec<Value>; 3], v2: &[Vec<Value>; 2]) {
    let forest = client.array("/api/v1/").await;
    assert_units("/api/v1/", &forest, &v1[0], Some("districts"));
    let mut districts = by_parent(&v1[1]);
    let mut wards = by_parent(&v1[2]);
    for province in &forest {
        let branches = province["districts"].as_array().unwrap();
        assert_units(
            code(province),
            branches,
            districts.remove(code(province)).unwrap_or_default(),
            Some("wards"),
        );
        for district in branches {
            assert_units(
                code(district),
                district["wards"].as_array().unwrap(),
                wards.remove(code(district)).unwrap_or_default(),
                None,
            );
        }
    }
    assert!(
        districts.is_empty() && wards.is_empty(),
        "v1 source has unvisited children"
    );

    let forest = client.array("/api/v2/").await;
    assert_units("/api/v2/", &forest, &v2[0], Some("wards"));
    let mut wards = by_parent(&v2[1]);
    for province in &forest {
        assert_units(
            code(province),
            province["wards"].as_array().unwrap(),
            wards.remove(code(province)).unwrap_or_default(),
            None,
        );
    }
    assert!(wards.is_empty(), "v2 source has unvisited wards");
}

fn by_parent(rows: &[Value]) -> BTreeMap<&str, Vec<&Value>> {
    let mut grouped = BTreeMap::<_, Vec<_>>::new();
    for row in rows {
        grouped
            .entry(row["parent_code"].as_str().unwrap())
            .or_default()
            .push(row);
    }
    grouped
}

fn children_sorted<'a>(rows: &'a [Value], parent: &str) -> Vec<&'a Value> {
    let mut children: Vec<_> = rows
        .iter()
        .filter(|row| row["parent_code"].as_str() == Some(parent))
        .collect();
    children.sort_by(|left, right| code(left).cmp(code(right)));
    children
}

pub(super) async fn check_children_slugs(
    client: &mut Client,
    v1: &[Vec<Value>; 3],
    v2: &[Vec<Value>; 2],
) {
    let chau_thanh: Vec<_> = v1[1]
        .iter()
        .filter(|row| row["slug"] == "chau-thanh")
        .map(code)
        .collect();
    assert!(
        chau_thanh.len() >= 2,
        "fixture must contain multiple chau-thanh districts"
    );
    let expected_wards: Vec<&Value> = v1[2]
        .iter()
        .filter(|row| {
            row["parent_code"]
                .as_str()
                .is_some_and(|parent| chau_thanh.contains(&parent))
        })
        .collect();
    let mut expected_wards: Vec<_> = expected_wards;
    expected_wards.sort_by(|left, right| code(left).cmp(code(right)));
    let path = "/api/v1/d/chau-thanh";
    let rows = client.array(path).await;
    assert_eq!(rows.len(), expected_wards.len(), "{path} row count");
    let mut sorted = rows.clone();
    sorted.sort_by_cached_key(|row| code(row).to_owned());
    assert_eq!(rows, sorted, "{path} must be ordered by code ascending");
    for (actual, expected) in rows.iter().zip(expected_wards) {
        assert_unit(actual, expected, None);
    }

    let ha_noi = find(&v1[0], "01");
    let districts = children_sorted(&v1[1], code(ha_noi));
    assert_units(
        "/api/v1/p/ha-noi",
        &client.array("/api/v1/p/ha-noi").await,
        districts,
        None,
    );

    let ha_noi_v2 = find(&v2[0], "01");
    let wards = children_sorted(&v2[1], code(ha_noi_v2));
    assert_units(
        "/api/v2/p/ha-noi",
        &client.array("/api/v2/p/ha-noi").await,
        wards,
        None,
    );

    let ba_dinh_wards = children_sorted(&v1[2], "001");
    assert_units(
        "/api/v1/d/001",
        &client.array("/api/v1/d/001").await,
        ba_dinh_wards,
        None,
    );

    for path in [
        "/api/v1/p/khong-ton-tai",
        "/api/v1/d/khong-ton-tai",
        "/api/v2/p/khong-ton-tai",
        "/api/v1/w/phuc-xa",
        "/api/v2/w/tan-thanh",
        "/api/v2/w/ngoc-ha",
    ] {
        client.error(path, 404, "NOT_FOUND").await;
    }
}

pub(super) async fn check_paths(client: &mut Client, v1: &[Vec<Value>; 3], v2: &[Vec<Value>; 2]) {
    let ward_v1 = find(&v1[2], "00001");
    let district_v1 = find(&v1[1], "001");
    let province_v1 = find(&v1[0], "01");
    let ward_v2 = find(&v2[1], "00008");
    let province_v2 = find(&v2[0], "01");

    let path_v1_ward = client.array("/api/v1/w/00001/path").await;
    assert_eq!(path_v1_ward.len(), 1, "/api/v1/w/00001/path");
    let entry = &path_v1_ward[0];
    assert_path_unit(&entry["province"], province_v1, "v1 ward path province");
    assert_path_unit(&entry["district"], district_v1, "v1 ward path district");
    assert_path_unit(&entry["ward"], ward_v1, "v1 ward path ward");

    let path_v1_district = client.array("/api/v1/d/001/path").await;
    assert_eq!(path_v1_district.len(), 1, "/api/v1/d/001/path");
    let entry = &path_v1_district[0];
    assert_path_unit(&entry["province"], province_v1, "v1 district path province");
    assert_path_unit(&entry["district"], district_v1, "v1 district path district");
    assert!(entry.get("ward").is_none(), "v1 district path has no ward");

    let path_v2_ward = client.array("/api/v2/w/00008/path").await;
    assert_eq!(path_v2_ward.len(), 1, "/api/v2/w/00008/path");
    let entry = &path_v2_ward[0];
    assert_path_unit(&entry["province"], province_v2, "v2 ward path province");
    assert_path_unit(&entry["ward"], ward_v2, "v2 ward path ward");
    assert!(
        entry.get("district").is_none(),
        "v2 ward path has no district"
    );

    let path_v1_ward_en = client.array("/api/v1/w/00001/path?local=en").await;
    assert_eq!(path_v1_ward_en.len(), 1, "/api/v1/w/00001/path?local=en");
    let entry = &path_v1_ward_en[0];
    assert_eq!(
        entry["province"]["name"], "Ha Noi",
        "v1 ward path en province"
    );
    assert_eq!(
        entry["district"]["name"], "Ba Dinh",
        "v1 ward path en district"
    );
    assert_eq!(entry["ward"]["name"], "Phuc Xa", "v1 ward path en ward");

    let path_v2_ward_en = client.array("/api/v2/w/00008/path?local=en").await;
    assert_eq!(path_v2_ward_en.len(), 1, "/api/v2/w/00008/path?local=en");
    let entry = &path_v2_ward_en[0];
    assert_eq!(
        entry["province"]["name"], "Ha Noi",
        "v2 ward path en province"
    );
    assert_eq!(entry["ward"]["name"], "Ngoc Ha", "v2 ward path en ward");

    client.error("/api/v1/w/99999/path", 404, "NOT_FOUND").await;
    client.error("/api/v1/d/999/path", 404, "NOT_FOUND").await;
    client.error("/api/v2/w/99999/path", 404, "NOT_FOUND").await;
}

fn assert_path_unit(actual: &Value, expected: &Value, label: &str) {
    let code = code(expected);
    let object = actual.as_object().expect("unit must be an object");
    assert_eq!(object.len(), 5, "{label} unit {code}: {actual}");
    for field in ["code", "name", "full_name"] {
        assert!(
            actual[field].is_string(),
            "{label} unit {code} field {field}"
        );
        assert_eq!(
            actual[field], expected[field],
            "{label} unit {code} field {field}"
        );
    }
    let type_key = expected["type"].as_str().unwrap();
    let label_expected = match type_key {
        "province" => "Tỉnh",
        "central_city" | "provincial_city" | "municipal_city" => "Thành phố",
        "district" => "Huyện",
        "urban_district" => "Quận",
        "town" => "Thị xã",
        "commune" => "Xã",
        "ward" => "Phường",
        "township" => "Thị trấn",
        "special_zone" => "Đặc khu",
        key => panic!("unknown fixture type: {key}"),
    };
    assert_eq!(
        actual["type"], label_expected,
        "{label} unit {code} field type"
    );
    assert_eq!(
        actual["slug"],
        expected_slug(expected["name"].as_str().unwrap()),
        "{label} unit {code} field slug"
    );
}

pub(super) async fn check_locales(client: &mut Client) {
    let hanoi = json!({"code":"01", "name":"Ha Noi", "full_name":"Ha Noi City", "type":"Centrally Governed City", "slug":"ha-noi"});
    let ba_dinh = json!({"code":"001", "name":"Ba Dinh", "full_name":"Ba Dinh District", "type":"Urban District", "slug":"ba-dinh"});
    let phuc_xa = json!({"code":"00001", "name":"Phuc Xa", "full_name":"Phuc Xa Ward", "type":"Ward", "slug":"phuc-xa"});
    let ngoc_ha = json!({"code":"00008", "name":"Ngoc Ha", "full_name":"Ngoc Ha Ward", "type":"Ward", "slug":"ngoc-ha"});

    let historical = client.array("/api/v1/?local=en").await;
    let historical_hanoi = find(&historical, "01");
    let district = find(historical_hanoi["districts"].as_array().unwrap(), "001");
    let ward = find(district["wards"].as_array().unwrap(), "00001");
    let current = client.array("/api/v2/?local=en").await;
    let current_hanoi = find(&current, "01");
    let current_ward = find(current_hanoi["wards"].as_array().unwrap(), "00008");
    for (node, fields) in [
        (historical_hanoi, &hanoi),
        (district, &ba_dinh),
        (current_hanoi, &hanoi),
    ] {
        assert_eq!(node.as_object().unwrap().len(), 6, "unit {}", code(node));
        for (key, expected) in fields.as_object().unwrap() {
            assert_eq!(&node[key], expected, "unit {} field {key}", code(node));
        }
    }
    assert_eq!(ward, &phuc_xa);
    assert_eq!(current_ward, &ngoc_ha);

    let v1_districts_en = client.array("/api/v1/p/01?local=en").await;
    assert_eq!(find(&v1_districts_en, "001"), &ba_dinh);
    assert_eq!(
        client.array("/api/v1/p/ha-noi?local=en").await,
        v1_districts_en
    );

    let v1_wards_en = client.array("/api/v1/d/001?local=en").await;
    assert_eq!(find(&v1_wards_en, "00001"), &phuc_xa);
    assert_eq!(
        client.array("/api/v1/d/ba-dinh?local=en").await,
        v1_wards_en
    );

    let v2_wards_en = client.array("/api/v2/p/01?local=en").await;
    assert_eq!(find(&v2_wards_en, "00008"), &ngoc_ha);
    assert_eq!(client.array("/api/v2/p/ha-noi?local=en").await, v2_wards_en);

    let default = client.array("/api/v1/d/001").await;
    let phuc_xa_vn = json!({"code":"00001", "name":"Phúc Xá", "full_name":"Phường Phúc Xá", "type":"Phường", "slug":"phuc-xa"});
    assert_eq!(find(&default, "00001"), &phuc_xa_vn);
    assert_eq!(client.array("/api/v1/d/001?local=vn").await, default);

    let hcm_vn = client.array("/api/v2/p/79?local=vn").await;
    assert_eq!(
        client.array("/api/v2/p/tp-ho-chi-minh?local=vn").await,
        hcm_vn
    );
    let hcm_en = client.array("/api/v2/p/79?local=en").await;
    assert_eq!(client.array("/api/v2/p/ho-chi-minh?local=en").await, hcm_en);

    client
        .error("/api/v2/p/khong-ton-tai?local=vn", 404, "NOT_FOUND")
        .await;
    client
        .error("/api/v2/p/99?local=en", 404, "NOT_FOUND")
        .await;
}

pub(super) async fn check_invalid_requests(client: &mut Client) {
    for route in [
        "/api/v1/",
        "/api/v1/p/01",
        "/api/v1/d/001",
        "/api/v1/d/001/path",
        "/api/v1/w/00001/path",
        "/api/v2/",
        "/api/v2/p/01",
        "/api/v2/w/00008/path",
    ] {
        for value in ["fr", "", "EN", "vi", "%20"] {
            let path = format!("{route}?local={value}");
            assert_eq!(
                client.error(&path, 422, "VALIDATION_ERROR").await,
                json!({"local": ["Use vn or en"]}),
                "{path}"
            );
        }
        for query in ["local=en&local=vn", "locale=en", "local=en&unknown=1"] {
            client
                .error(&format!("{route}?{query}"), 400, "BAD_REQUEST")
                .await;
        }
        client
            .request("HEAD", &format!("{route}?local=en"), 200)
            .await;
        client
            .request("HEAD", &format!("{route}?local=fr"), 422)
            .await;
    }
    for path in [
        "/api/v1/administrative-units",
        "/api/v1/administrative-units/01",
        "/api/v1/administrative-units/01/children",
        "/api/v1/legacy-units",
        "/api/v1/mappings",
        "/api/v1/datasets",
        "/api/v1/datasets/current",
        "/api/v1/datasets/versions/vietgeo-2026-11-02",
        "/api/v1/datasets/versions/vietgeo-2026-11-02/changes",
        "/api/v1/p/",
        "/api/v1/d/",
        "/api/v1/w/",
        "/api/v2/p/",
        "/api/v2/w/",
        "/api/v1/p/?slug=AB",
        "/api/v1/w/?limit=1",
        "/api/v2/p/?unknown=1",
        "/api/v2/d/",
        "/api/v2/d/001",
        "/api/v1/p/99",
        "/api/v1/p/khong-ton-tai",
        "/api/v1/d/999",
        "/api/v1/d/khong-ton-tai",
        "/api/v1/d/00a",
        "/api/v1/w/00000",
        "/api/v1/w/00001",
        "/api/v1/w/not_exists",
        "/api/v1/w/1",
        "/api/v2/p/99",
        "/api/v2/w/00000",
        "/api/v2/w/00008",
        "/api/v2/w/abcde",
        "/api/v2/w/tan-thanh",
    ] {
        client.error(path, 404, "NOT_FOUND").await;
    }
    for path in [
        "/api/v1/?level=1",
        "/api/v1/p/01?q=01",
        "/api/v1/d/001?sort=code",
        "/api/v1/w/00001/path?parent_code=01",
        "/api/v2/w/00008/path?limit=1",
        "/api/v2/?dataset_version=old",
        "/api/v2/p/01?level=1",
        "/api/v2/p/01?dataset_version=old",
    ] {
        client.error(path, 400, "BAD_REQUEST").await;
    }
    for (path, field) in [
        ("/api/v1/p/001", "code"),
        ("/api/v1/d/01", "code"),
        ("/api/v1/p/HA_NOI", "code"),
        ("/api/v1/p/a_b", "code"),
        ("/api/v1/d/001/path?local=fr", "local"),
        ("/api/v1/d/01/path", "code"),
        ("/api/v1/w/001/path", "code"),
        ("/api/v1/w/00001/path?local=fr", "local"),
        ("/api/v2/p/00008", "code"),
        ("/api/v2/p/HA_NOI", "code"),
        ("/api/v2/w/00008/path?local=fr", "local"),
        ("/api/v2/w/01/path", "code"),
    ] {
        client.validation(path, field).await;
    }
    client
        .method_error("POST", "/api/v1/p/01", 405, "METHOD_NOT_ALLOWED")
        .await;
    client
        .method_error("POST", "/api/v2/p/01", 405, "METHOD_NOT_ALLOWED")
        .await;
}

pub(super) async fn check_children(
    client: &mut Client,
    v1: &[Vec<Value>; 3],
    v2: &[Vec<Value>; 2],
) {
    for (prefix, parents, children) in [
        ("/api/v1/p/", v1[0].as_slice(), v1[1].as_slice()),
        ("/api/v1/d/", v1[1].as_slice(), v1[2].as_slice()),
        ("/api/v2/p/", v2[0].as_slice(), v2[1].as_slice()),
    ] {
        let grouped = by_parent(children);
        for parent in parents {
            let path = format!("{prefix}{}", code(parent));
            let expected = grouped.get(code(parent)).map(Vec::as_slice).unwrap_or(&[]);
            let actual = client.array(&path).await;
            assert_eq!(actual.len(), expected.len(), "{path}: row count");
            for (actual, expected) in actual.iter().zip(expected.iter().copied()) {
                assert_unit(actual, expected, None);
            }
        }
    }
}
