use super::super::model::{Filter, Locale, Sort, UnitRow};
use super::{
    CatalogSnapshot, ResponseKey, SnapshotRow,
    response_cache::{MAX_ENTRIES, MAX_TOTAL_BYTES},
};
use crate::response::ApiError;

/// Fold tên như PostgreSQL sau khi bỏ dấu tiếng Việt: chỉ còn ASCII
/// thường để phép so sánh byte khớp `COLLATE "C"`. Dùng cùng kiểu bảng
/// ký tự `UPPER_VI`/`LOWER_VI` như `repository.rs`.
fn fold(name: &str) -> String {
    const UPPER_VI: &str = "ÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬĐÈÉẺẼẸÊỀẾỂỄỆÌÍỈĨỊÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢÙÚỦŨỤƯỪỨỬỮỰỲÝỶỸỴ";
    const LOWER_VI: &str = "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵ";
    let upper: Vec<char> = UPPER_VI.chars().collect();
    let lower: Vec<char> = LOWER_VI.chars().collect();
    name.chars()
        .map(|c| {
            lower
                .iter()
                .position(|&l| l == c)
                .map_or(c, |index| upper[index])
        })
        .flat_map(char::to_lowercase)
        .collect()
}

fn row(
    level: i16,
    parent_code: Option<&str>,
    type_key: &str,
    code: &str,
    name: &str,
    slug: &str,
) -> SnapshotRow {
    SnapshotRow {
        level,
        parent_code: parent_code.map(str::to_owned),
        type_key: type_key.to_owned(),
        folded_name: fold(name),
        unit: UnitRow {
            code: code.to_owned(),
            name: name.to_owned(),
            full_name: name.to_owned(),
            type_label: type_key.to_owned(),
            slug: slug.to_owned(),
        },
    }
}

/// Cây mẫu (dạng lịch sử): tỉnh 01, huyện 001/002, ward 00001/00002 thuộc
/// huyện 001, ward 00003 thuộc huyện 002.
pub(super) fn sample_rows() -> Vec<SnapshotRow> {
    vec![
        row(1, None, "province", "01", "Hà Nội", "ha-noi"),
        row(2, Some("01"), "district", "001", "Quận A", "quan-a"),
        row(2, Some("01"), "district", "002", "Huyện B", "huyen-b"),
        row(3, Some("001"), "ward", "00001", "Phường 1", "phuong-1"),
        row(3, Some("001"), "ward", "00002", "Phường 2", "phuong-2"),
        row(3, Some("002"), "ward", "00003", "Xã C", "xa-c"),
    ]
}

fn sample_snapshot() -> CatalogSnapshot {
    CatalogSnapshot::new(sample_rows())
}

fn list_filter(
    level: i16,
    parent_code: Option<&'static str>,
    type_key: Option<&'static str>,
    slug: Option<&'static str>,
    sort: Sort,
) -> Filter<'static> {
    Filter {
        level,
        locale: Locale::Vn,
        parent_code,
        type_key,
        slug,
        sort,
    }
}

fn codes<'a>(units: &[&'a UnitRow]) -> Vec<&'a str> {
    units.iter().map(|unit| unit.code.as_str()).collect()
}

#[test]
fn list_filters_by_level_parent_type_and_slug() {
    let snapshot = sample_snapshot();

    // Lọc cấp tỉnh luôn hoạt động.
    let provinces = snapshot.list(&list_filter(1, None, None, None, Sort::Code));
    assert_eq!(codes(&provinces), vec!["01"]);

    // Ward lịch sử cấp 3 lọc theo mã huyện trực tiếp.
    let wards_of_001 = snapshot.list(&list_filter(3, Some("001"), None, None, Sort::Code));
    assert_eq!(codes(&wards_of_001), vec!["00001", "00002"]);

    // Ngoại lệ: ward lịch sử nhận mã tỉnh 2 chữ số; huyện 001 và 002 đều
    // trỏ về tỉnh 01 nên cả ward của hai huyện được trả về.
    let wards_of_province = snapshot.list(&list_filter(3, Some("01"), None, None, Sort::Code));
    assert_eq!(codes(&wards_of_province), vec!["00001", "00002", "00003"]);

    // type_key là điều kiện AND với cấp.
    let districts = snapshot.list(&list_filter(
        2,
        Some("01"),
        Some("district"),
        None,
        Sort::Code,
    ));
    assert_eq!(codes(&districts), vec!["001", "002"]);

    // slug là điều kiện AND với type_key.
    let by_slug = snapshot.list(&list_filter(
        3,
        None,
        Some("ward"),
        Some("xa-c"),
        Sort::Code,
    ));
    assert_eq!(codes(&by_slug), vec!["00003"]);

    // type_key sai loại thì rỗng.
    let wrong_type = snapshot.list(&list_filter(3, None, Some("district"), None, Sort::Code));
    assert!(wrong_type.is_empty());
}

#[test]
fn list_sorts_by_code_and_by_folded_name_with_code_tiebreak() {
    let snapshot = sample_snapshot();

    let by_code = snapshot.list(&list_filter(2, None, None, None, Sort::Code));
    assert_eq!(codes(&by_code), vec!["001", "002"]);

    // "huyen b" (002) trước "quan a" (001) sau khi fold.
    let by_name = snapshot.list(&list_filter(2, None, None, None, Sort::Name));
    assert_eq!(codes(&by_name), vec!["002", "001"]);

    // Hai đơn vị cùng folded_name: mã là tiêu chí phụ tăng dần.
    let mut rows = sample_rows();
    rows[1].folded_name = "aaa".into();
    rows[2].folded_name = "aaa".into();
    rows[1].unit.code = "009".into();
    let snapshot = CatalogSnapshot::new(rows);
    let by_name = snapshot.list(&list_filter(2, None, None, None, Sort::Name));
    assert_eq!(codes(&by_name), vec!["002", "009"]);
}

#[test]
fn name_sort_is_byte_wise_like_collate_c() {
    // Rust String Ord và COLLATE "C" đều so theo byte UTF-8, không bỏ dấu:
    // "hoàn kiếm" (o = 0x6f) đứng trước "hà" (à = 0xc3...), còn chuỗi
    // tiền tố "hà" đứng trước "hà nội".
    let rows = vec![
        row(1, None, "province", "01", "Hà Nội", "ha-noi"),
        row(1, None, "province", "02", "Hà", "ha"),
        row(1, None, "province", "03", "Hoàn Kiếm", "hoan-kiem"),
    ];
    let snapshot = CatalogSnapshot::new(rows);
    let by_name = snapshot.list(&list_filter(1, None, None, None, Sort::Name));
    assert_eq!(codes(&by_name), vec!["03", "02", "01"]);
}

#[test]
fn detail_code_returns_single_unit_and_detail_slug_orders_by_code() {
    let snapshot = sample_snapshot();

    let unit = snapshot.detail_code(2, "001").expect("mã 001 phải tồn tại");
    assert_eq!(unit.name, "Quận A");
    assert!(snapshot.detail_code(2, "999").is_none());

    // Nhiều đơn vị cùng slug: trả về sắp xếp theo mã tăng dần.
    let mut rows = sample_rows();
    rows.push(row(
        3,
        Some("002"),
        "ward",
        "00004",
        "Phường khác",
        "phuong-1",
    ));
    let snapshot = CatalogSnapshot::new(rows);
    let units = snapshot.detail_slug(3, "phuong-1");
    assert_eq!(codes(&units), vec!["00001", "00004"]);

    assert!(snapshot.detail_slug(3, "khong-co").is_empty());
}

#[test]
fn path_returns_child_to_parent_order() {
    let snapshot = sample_snapshot();

    // Ward 00002: đường đi ward → huyện → tỉnh (con→cha, như ORDER BY depth).
    let path = snapshot.path(3, "00002");
    let levels: Vec<i16> = path.iter().map(|(level, _)| *level).collect();
    let path_codes: Vec<&str> = path.iter().map(|(_, unit)| unit.code.as_str()).collect();
    assert_eq!(levels, vec![3, 2, 1]);
    assert_eq!(path_codes, vec!["00002", "001", "01"]);

    // Dạng hiện tại (cấp 2 là ward): ward → tỉnh.
    let rows = vec![
        row(1, None, "province", "01", "Hà Nội", "ha-noi"),
        row(2, Some("01"), "ward", "00008", "Phường 8", "phuong-8"),
    ];
    let current = CatalogSnapshot::new(rows);
    let path = current.path(2, "00008");
    let path_codes: Vec<&str> = path.iter().map(|(_, unit)| unit.code.as_str()).collect();
    assert_eq!(path_codes, vec!["00008", "01"]);

    // Mã không tồn tại: rỗng.
    assert!(snapshot.path(3, "99999").is_empty());
}

#[test]
fn snapshot_is_empty_and_tree_helpers() {
    let snapshot = sample_snapshot();
    assert!(!snapshot.is_empty());
    assert_eq!(snapshot.tree_rows().len(), 6);

    let empty = CatalogSnapshot::new(Vec::new());
    assert!(empty.is_empty());
    assert!(
        empty
            .list(&list_filter(1, None, None, None, Sort::Code))
            .is_empty()
    );
    assert!(empty.detail_code(1, "01").is_none());
    assert!(empty.path(1, "01").is_empty());
}
#[test]
fn json_cache_returns_hits_and_separates_keys() {
    let snapshot = sample_snapshot();
    let key = ResponseKey::Tree { get: false };

    // MISS đầu tiên.
    let (body, hit) = snapshot
        .json(key.clone(), || Ok(["a"]))
        .expect("encode phải thành công");
    assert!(!hit);
    assert_eq!(body.len(), 5); // ["a"]

    // Chạm cache lần hai: không gọi load.
    let (body, hit) = snapshot
        .json(key.clone(), || -> Result<(), ApiError> {
            panic!("cache hit không được gọi load")
        })
        .expect("phải trả cache");
    assert!(hit);
    assert_eq!(body.len(), 5);

    // Khóa khác (get=true) là MISS riêng.
    let (body, hit) = snapshot
        .json(ResponseKey::Tree { get: true }, || Ok(["bb"]))
        .expect("khóa khác phải MISS");
    assert!(!hit);
    assert_ne!(body.len(), 5);

    // Lỗi khi load không được cache: lần sau vẫn gọi load.
    let detail = ResponseKey::Detail {
        level: 1,
        value: "01".into(),
    };
    assert!(
        snapshot
            .json(detail.clone(), || Err::<(), _>(ApiError::not_found()))
            .is_err()
    );
    let (_, hit) = snapshot
        .json(detail, || Ok(["c"]))
        .expect("load lại sau lỗi");
    assert!(!hit);
}

#[test]
fn json_cache_key_separation_for_list_variants() {
    let snapshot = sample_snapshot();
    let base = ResponseKey::List {
        get: false,
        level: 3,
        parent_code: Some("01".into()),
        type_key: None,
        slug: None,
        sort: Sort::Code,
    };
    let (first, _) = snapshot.json(base.clone(), || Ok(["x"])).unwrap();

    // Đổi slug => khóa khác => MISS, payload khác độ dài.
    let changed = ResponseKey::List {
        get: false,
        level: 3,
        parent_code: Some("01".into()),
        type_key: None,
        slug: Some("xa-c".into()),
        sort: Sort::Code,
    };
    let (second, hit) = snapshot.json(changed, || Ok(["yyy"])).unwrap();
    assert!(!hit);
    assert_ne!(first.len(), second.len());
}

#[test]
fn json_cache_evicts_when_entry_limit_is_reached() {
    let snapshot = sample_snapshot();
    let keys: Vec<ResponseKey> = (0..MAX_ENTRIES)
        .map(|index| ResponseKey::Path {
            level: 1,
            code: format!("{index:02}"),
        })
        .collect();

    for key in &keys {
        snapshot.json(key.clone(), || Ok([1u8; 8])).unwrap();
    }
    // Đã đủ 128 entry; entry thứ 129 phải trigger clear-then-insert.
    let overflow = ResponseKey::Path {
        level: 1,
        code: "ff".into(),
    };
    let (_, hit) = snapshot.json(overflow, || Ok([2u8; 8])).unwrap();
    assert!(!hit);

    // Sau eviction, entry đầu tiên không còn trong cache.
    let (_, hit) = snapshot.json(keys[0].clone(), || Ok([3u8; 8])).unwrap();
    assert!(!hit);
}

#[test]
fn json_cache_serves_but_never_caches_oversized_payload() {
    let snapshot = sample_snapshot();
    // Payload string 16 MiB: encode ra 16 MiB + 2 byte nháy => quá limit.
    let oversized = "x".repeat(MAX_TOTAL_BYTES);

    let (body, hit) = snapshot
        .json(ResponseKey::Tree { get: false }, || Ok(oversized.clone()))
        .unwrap();
    assert!(!hit);
    assert_eq!(body.len(), MAX_TOTAL_BYTES + 2);

    // Lần sau vẫn là MISS và payload vẫn được trả.
    let (body, hit) = snapshot
        .json(ResponseKey::Tree { get: false }, || Ok(oversized.clone()))
        .unwrap();
    assert!(!hit);
    assert_eq!(body.len(), MAX_TOTAL_BYTES + 2);
}

#[test]
fn json_cache_evicts_when_total_bytes_overflow() {
    let snapshot = sample_snapshot();
    // Mỗi payload encode ra ~8 MiB (< limit một mình); hai payload cộng
    // lại vượt 16 MiB nên entry thứ hai trigger clear-then-insert.
    let payload = "y".repeat(MAX_TOTAL_BYTES / 2 + 100);
    let first = ResponseKey::Path {
        level: 1,
        code: "01".into(),
    };
    snapshot
        .json(first.clone(), || Ok(payload.clone()))
        .unwrap();

    let second = ResponseKey::Path {
        level: 1,
        code: "02".into(),
    };
    snapshot.json(second, || Ok(payload.clone())).unwrap();

    // Entry đầu tiên đã bị eviction vì tổng byte vượt limit.
    let (_, hit) = snapshot.json(first, || Ok("z".to_owned())).unwrap();
    assert!(!hit);
}
