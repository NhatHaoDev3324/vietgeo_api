use super::{
    Client,
    unit_checks::{assert_unit, assert_units, expected_slug, find},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    net::SocketAddr,
};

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

pub(super) async fn check_detail_slugs(
    client: &mut Client,
    v1: &[Vec<Value>; 3],
    v2: &[Vec<Value>; 2],
) {
    let tan_thanh: Vec<_> = v2[1]
        .iter()
        .filter(|row| row["slug"] == "tan-thanh")
        .collect();
    assert!(
        tan_thanh.len() >= 2,
        "fixture must contain multiple tan-thanh wards"
    );
    let path = "/api/v2/w/tan-thanh";
    let rows = client.array(path).await;
    assert_eq!(rows.len(), tan_thanh.len(), "{path} row count");
    let mut sorted = rows.clone();
    sorted.sort_by_cached_key(|row| code(row).to_owned());
    assert_eq!(rows, sorted, "{path} must be ordered by code ascending");
    for (actual, expected) in rows.iter().zip(tan_thanh.iter()) {
        assert_unit(actual, expected, None);
    }

    let chau_thanh: Vec<_> = v1[1]
        .iter()
        .filter(|row| row["slug"] == "chau-thanh")
        .collect();
    assert!(
        chau_thanh.len() >= 2,
        "fixture must contain multiple chau-thanh districts"
    );
    let path = "/api/v1/d/chau-thanh";
    let rows = client.array(path).await;
    assert_eq!(rows.len(), chau_thanh.len(), "{path} row count");
    let mut sorted = rows.clone();
    sorted.sort_by_cached_key(|row| code(row).to_owned());
    assert_eq!(rows, sorted, "{path} must be ordered by code ascending");
    for (actual, expected) in rows.iter().zip(chau_thanh.iter()) {
        assert_unit(actual, expected, None);
    }

    let phuc_xa = find(&v1[2], "00001");
    assert_units(
        "/api/v1/w/phuc-xa",
        &client.array("/api/v1/w/phuc-xa").await,
        [phuc_xa],
        None,
    );
    let ha_noi = find(&v2[0], "01");
    assert_units(
        "/api/v2/p/ha-noi",
        &client.array("/api/v2/p/ha-noi").await,
        [ha_noi],
        None,
    );

    let phuc_xa_en = client.array("/api/v1/w/phuc-xa?local=en").await;
    assert_eq!(phuc_xa_en.len(), 1, "/api/v1/w/phuc-xa?local=en");
    assert_eq!(phuc_xa_en[0]["code"], "00001", "en slug lookup");

    client
        .error("/api/v1/w/khong-ton-tai", 404, "NOT_FOUND")
        .await;
    client
        .error("/api/v2/w/khong-ton-tai", 404, "NOT_FOUND")
        .await;
    client
        .error("/api/v1/p/khong-ton-tai", 404, "NOT_FOUND")
        .await;
}

pub(super) async fn check_filters(client: &mut Client, v1: &[Vec<Value>; 3], v2: &[Vec<Value>; 2]) {
    let district = find(&v1[1], "001");
    let ward = find(&v1[2], "00001");
    let hanoi_districts: BTreeSet<_> = v1[1]
        .iter()
        .filter(|row| row["parent_code"] == "01")
        .map(code)
        .collect();
    let hanoi_wards: Vec<_> = v1[2]
        .iter()
        .filter(|row| hanoi_districts.contains(row["parent_code"].as_str().unwrap()))
        .collect();
    let district_wards: Vec<_> = v1[2]
        .iter()
        .filter(|row| row["parent_code"] == "001")
        .collect();
    let current_wards: Vec<_> = v2[1]
        .iter()
        .filter(|row| row["parent_code"] == "01")
        .collect();
    let special_zones: Vec<_> = v2[1]
        .iter()
        .filter(|row| row["type"] == "special_zone")
        .collect();
    let hanoi_districts_list: Vec<_> = v1[1]
        .iter()
        .filter(|row| row["parent_code"] == "01")
        .collect();
    assert!(hanoi_wards.len() > district_wards.len());
    for (path, expected) in [
        ("/api/v1/d/?parent_code=01", hanoi_districts_list),
        ("/api/v1/w/?parent_code=001", district_wards),
        ("/api/v1/w/?parent_code=01&sort=code", hanoi_wards),
        ("/api/v2/w/?parent_code=01", current_wards),
        ("/api/v2/w/?type=special_zone", special_zones),
    ] {
        assert_units(path, &client.array(path).await, expected, None);
    }
    for (path, expected) in [
        (
            "/api/v1/p/?type=central_city&slug=ha-noi",
            find(&v1[0], "01"),
        ),
        ("/api/v1/d/?type=urban_district&slug=ba-dinh", district),
        ("/api/v1/w/?parent_code=01&type=ward&slug=phuc-xa", ward),
        (
            "/api/v2/p/?type=central_city&slug=ha-noi",
            find(&v2[0], "01"),
        ),
        (
            "/api/v2/w/?parent_code=01&type=ward&slug=ngoc-ha",
            find(&v2[1], "00008"),
        ),
        (
            "/api/v2/w/?type=special_zone&slug=hoang-sa",
            find(&v2[1], "20333"),
        ),
    ] {
        assert_units(path, &client.array(path).await, [expected], None);
    }
    for path in [
        "/api/v1/w/?parent_code=999",
        "/api/v1/w/?parent_code=00",
        "/api/v1/w/?type=commune&slug=phuc-xa",
        "/api/v2/w/?parent_code=04&slug=ngoc-ha",
        "/api/v2/w/?parent_code=99",
        "/api/v2/p/?type=ward",
        "/api/v1/d/?slug=khong-khop-slug",
        "/api/v2/w/?slug=khong-khop-slug",
    ] {
        assert!(client.array(path).await.is_empty(), "{path}");
    }

    let tan_thanh: Vec<_> = v2[1]
        .iter()
        .filter(|row| row["slug"] == "tan-thanh")
        .collect();
    assert!(
        tan_thanh.len() >= 2,
        "fixture must contain multiple tan-thanh wards"
    );
    assert_units(
        "/api/v2/w/?slug=tan-thanh",
        &client.array("/api/v2/w/?slug=tan-thanh").await,
        tan_thanh,
        None,
    );

    let chau_thanh: Vec<_> = v1[1]
        .iter()
        .filter(|row| row["slug"] == "chau-thanh")
        .collect();
    assert!(
        chau_thanh.len() >= 2,
        "fixture must contain multiple chau-thanh districts"
    );
    assert_units(
        "/api/v1/d/?slug=chau-thanh",
        &client.array("/api/v1/d/?slug=chau-thanh").await,
        chau_thanh,
        None,
    );

    let slug_one: Vec<_> = v1[2].iter().filter(|row| row["slug"] == "1").collect();
    assert!(!slug_one.is_empty(), "fixture must contain numeric slug 1");
    assert_units(
        "/api/v1/w/?slug=1",
        &client.array("/api/v1/w/?slug=1").await,
        slug_one,
        None,
    );

    for (path, all) in [
        ("/api/v1/p/?sort=name", &v1[0]),
        ("/api/v2/p/?sort=name", &v2[0]),
    ] {
        let mut ordered: Vec<_> = all.iter().collect();
        ordered.sort_by_cached_key(|&unit| {
            (unit["name"].as_str().unwrap().to_lowercase(), code(unit))
        });
        assert_units(path, &client.array(path).await, ordered, None);
    }

    let all_wards = client.array("/api/v2/w/").await;
    let slug_wards = client.array("/api/v2/w/?slug=tan-thanh").await;
    assert!(
        slug_wards.len() < all_wards.len(),
        "slug filter must not return the cached full list"
    );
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

    let ho_chi_minh = json!({"code":"79", "name":"Ho Chi Minh", "full_name":"Ho Chi Minh City", "type":"Centrally Governed City", "slug":"ho-chi-minh"});
    let hoang_sa = json!({"code":"20333", "name":"Hoang Sa", "full_name":"Hoang Sa Special Zone", "type":"Special Zone", "slug":"hoang-sa"});
    let numbered_ward =
        json!({"code":"19333", "name":"1", "full_name":"Ward 1", "type":"Ward", "slug":"1"});
    for (path, expected) in [
        ("/api/v1/p/?local=en&slug=ha-noi", &hanoi),
        ("/api/v1/p/01?local=en", &hanoi),
        (
            "/api/v1/d/?local=en&type=urban_district&slug=ba-dinh",
            &ba_dinh,
        ),
        ("/api/v1/d/001?local=en", &ba_dinh),
        (
            "/api/v1/w/?local=en&parent_code=001&type=ward&slug=phuc-xa",
            &phuc_xa,
        ),
        ("/api/v1/w/00001?local=en", &phuc_xa),
        ("/api/v2/p/?local=en&slug=ho-chi-minh", &ho_chi_minh),
        ("/api/v2/p/79?local=en", &ho_chi_minh),
        (
            "/api/v2/w/?local=en&parent_code=01&type=ward&slug=ngoc-ha",
            &ngoc_ha,
        ),
        ("/api/v2/w/00008?local=en", &ngoc_ha),
        ("/api/v2/w/20333?local=en", &hoang_sa),
        ("/api/v1/w/19333?local=en", &numbered_ward),
    ] {
        assert_eq!(
            client.array(path).await.as_slice(),
            std::slice::from_ref(expected),
            "{path}"
        );
    }

    let default = client.array("/api/v1/w/00001").await;
    assert_eq!(
        default,
        [
            json!({"code":"00001", "name":"Phúc Xá", "full_name":"Phường Phúc Xá", "type":"Phường", "slug":"phuc-xa"})
        ]
    );
    assert_eq!(client.array("/api/v1/w/00001?local=vn").await, default);
    let vietnamese_city = client.array("/api/v2/p/79?local=vn").await;
    assert_eq!(find(&vietnamese_city, "79")["name"], "TP. Hồ Chí Minh");
    assert_eq!(find(&vietnamese_city, "79")["slug"], "tp-ho-chi-minh");

    for (locale, first, second) in [("en", "11", "01"), ("vn", "01", "11")] {
        let rows = client
            .array(&format!("/api/v2/p/?local={locale}&sort=name"))
            .await;
        let position = |target| rows.iter().position(|unit| code(unit) == target).unwrap();
        assert!(
            position(first) < position(second),
            "{locale}: {first} before {second}"
        );
    }
    for path in [
        "/api/v2/w/?local=en&parent_code=99",
        "/api/v2/p/?local=vn&slug=khong-ton-tai",
    ] {
        assert!(client.array(path).await.is_empty(), "{path}");
    }
    client
        .error("/api/v2/w/00000?local=en", 404, "NOT_FOUND")
        .await;
}

pub(super) async fn check_invalid_requests(client: &mut Client) {
    for route in [
        "/api/v1/",
        "/api/v1/w/",
        "/api/v1/w/00001",
        "/api/v2/",
        "/api/v2/w/",
        "/api/v2/w/00008",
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
        "/api/v2/d/",
        "/api/v2/d/001",
        "/api/v1/p/99",
        "/api/v1/d/999",
        "/api/v1/d/00a",
        "/api/v1/w/00000",
        "/api/v2/p/99",
        "/api/v2/w/00000",
        "/api/v2/w/abcde",
    ] {
        client.error(path, 404, "NOT_FOUND").await;
    }
    for path in [
        "/api/v1/?level=1",
        "/api/v1/p/01?q=01",
        "/api/v1/d/001?sort=code",
        "/api/v1/w/00001?parent_code=01",
        "/api/v1/p/?parent_code=01",
        "/api/v1/w/?limit=1",
        "/api/v1/d/?offset=1",
        "/api/v1/d/?dataset_version=old",
        "/api/v1/w/?parent_code=001&parent_code=01",
        "/api/v1/p/?q=ha-noi",
        "/api/v1/p/?level=1",
        "/api/v2/w/00008/path?limit=1",
        "/api/v2/?dataset_version=old",
        "/api/v2/p/01?level=1",
        "/api/v2/w/00008?dataset_version=old",
        "/api/v2/w/?dataset_version=old",
        "/api/v2/p/?parent_code=01",
        "/api/v2/w/?limit=1",
        "/api/v2/w/?offset=1",
        "/api/v2/p/?unknown=1",
        "/api/v2/p/?level=one",
        "/api/v2/p/?q=ha-noi",
        "/api/v2/w/?q=ngoc-ha",
    ] {
        client.error(path, 400, "BAD_REQUEST").await;
    }
    for (path, field) in [
        ("/api/v1/p/001", "code"),
        ("/api/v1/d/01", "code"),
        ("/api/v1/w/001", "code"),
        ("/api/v1/w/?parent_code=00001", "parent_code"),
        ("/api/v1/w/?parent_code=00a", "parent_code"),
        ("/api/v1/d/?parent_code=00001", "parent_code"),
        ("/api/v1/d/?parent_code=1", "parent_code"),
        ("/api/v1/d/?parent_code=00a", "parent_code"),
        ("/api/v1/d/001/path?local=fr", "local"),
        ("/api/v1/d/01/path", "code"),
        ("/api/v1/w/001/path", "code"),
        ("/api/v1/w/00001/path?local=fr", "local"),
        ("/api/v1/w/?type=special_zone", "type"),
        ("/api/v1/w/?type=Ward&local=en", "type"),
        ("/api/v1/d/?sort=rank", "sort"),
        ("/api/v1/p/?slug=AB", "slug"),
        ("/api/v1/p/?slug=a_b", "slug"),
        ("/api/v1/p/?slug=a--b", "slug"),
        ("/api/v1/p/?slug=-a", "slug"),
        ("/api/v1/p/?slug=a-", "slug"),
        ("/api/v1/p/?slug=a%20b", "slug"),
        ("/api/v1/p/?slug=ha%20noi", "slug"),
        ("/api/v1/p/?slug=%C3%A0", "slug"),
        ("/api/v1/p/HA_NOI", "code"),
        ("/api/v1/p/a_b", "code"),
        ("/api/v2/p/00008", "code"),
        ("/api/v2/w/01", "code"),
        ("/api/v2/w/00008/path?local=fr", "local"),
        ("/api/v2/w/01/path", "code"),
        ("/api/v2/w/?parent_code=001", "parent_code"),
        ("/api/v2/w/?type=township", "type"),
        ("/api/v2/w/?type=Ward&local=en", "type"),
        ("/api/v2/w/HA_NOI", "code"),
        ("/api/v2/w/12", "code"),
        ("/api/v2/w/?slug=AB", "slug"),
        ("/api/v2/w/?slug=a_b", "slug"),
    ] {
        client.validation(path, field).await;
    }
    let too_long = format!("/api/v2/p/?slug={}", "a".repeat(121));
    client.validation(&too_long, "slug").await;
    client
        .method_error("POST", "/api/v1/p/", 405, "METHOD_NOT_ALLOWED")
        .await;
    client
        .method_error("POST", "/api/v2/w/00008", 405, "METHOD_NOT_ALLOWED")
        .await;
}

pub(super) async fn check_details(address: SocketAddr, routes: &[(&str, &[Value])], lane: usize) {
    let mut client = Client::connect(address).await;
    for (route, rows) in routes {
        for expected in rows.iter().skip(lane).step_by(4) {
            let path = format!("{route}{}", code(expected));
            assert_units(&path, &client.array(&path).await, [expected], None);
        }
    }
}
