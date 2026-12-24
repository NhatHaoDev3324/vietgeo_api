use super::super::model::UnitRow;
use super::{
    CatalogSnapshot, ResponseKey, SnapshotRow,
    response_cache::{MAX_ENTRIES, MAX_TOTAL_BYTES},
};
use crate::response::ApiError;

fn row(
    level: i16,
    parent_code: Option<&str>,
    type_label: &str,
    code: &str,
    name: &str,
    slug: &str,
) -> SnapshotRow {
    SnapshotRow {
        level,
        parent_code: parent_code.map(str::to_owned),
        unit: UnitRow {
            code: code.to_owned(),
            name: name.to_owned(),
            full_name: name.to_owned(),
            type_label: type_label.to_owned(),
            slug: slug.to_owned(),
        },
    }
}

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

fn codes<'a>(units: &[&'a UnitRow]) -> Vec<&'a str> {
    units.iter().map(|unit| unit.code.as_str()).collect()
}

#[test]
fn children_code_returns_direct_children_ordered_by_code() {
    let snapshot = sample_snapshot();

    let districts = snapshot
        .children_code(1, "01")
        .expect("tỉnh 01 phải tồn tại");
    assert_eq!(codes(&districts), vec!["001", "002"]);

    let wards = snapshot
        .children_code(2, "001")
        .expect("huyện 001 phải tồn tại");
    assert_eq!(codes(&wards), vec!["00001", "00002"]);

    assert!(snapshot.children_code(2, "999").is_none());

    let mut rows = sample_rows();
    rows.push(row(2, Some("01"), "district", "003", "Huyện C", "huyen-c"));
    let snapshot = CatalogSnapshot::new(rows);
    let empty = snapshot
        .children_code(1, "01")
        .expect("tỉnh 01 phải tồn tại");
    assert_eq!(codes(&empty), vec!["001", "002", "003"]);
    assert!(
        snapshot
            .children_code(2, "003")
            .expect("huyện 003 phải tồn tại")
            .is_empty()
    );
}

#[test]
fn children_slug_returns_union_for_matching_parents() {
    let mut rows = sample_rows();
    rows.push(row(1, None, "province", "02", "TỈNH B", "tinh-b"));
    rows.push(row(2, Some("02"), "district", "004", "Quận A", "quan-a"));
    rows.push(row(3, Some("004"), "ward", "00004", "Phường 4", "phuong-4"));
    let snapshot = CatalogSnapshot::new(rows);

    let units = snapshot
        .children_slug(2, "quan-a")
        .expect("slug quan-a phải khớp huyện");
    assert_eq!(codes(&units), vec!["00001", "00002", "00004"]);

    assert!(snapshot.children_slug(2, "khong-co").is_none());
}

#[test]
fn path_returns_child_to_parent_order() {
    let snapshot = sample_snapshot();

    let path = snapshot.path(3, "00002");
    let levels: Vec<i16> = path.iter().map(|(level, _)| *level).collect();
    let path_codes: Vec<&str> = path.iter().map(|(_, unit)| unit.code.as_str()).collect();
    assert_eq!(levels, vec![3, 2, 1]);
    assert_eq!(path_codes, vec!["00002", "001", "01"]);

    let rows = vec![
        row(1, None, "province", "01", "Hà Nội", "ha-noi"),
        row(2, Some("01"), "ward", "00008", "Phường 8", "phuong-8"),
    ];
    let current = CatalogSnapshot::new(rows);
    let path = current.path(2, "00008");
    let path_codes: Vec<&str> = path.iter().map(|(_, unit)| unit.code.as_str()).collect();
    assert_eq!(path_codes, vec!["00008", "01"]);

    assert!(snapshot.path(3, "99999").is_empty());
}

#[test]
fn snapshot_is_empty_and_tree_helpers() {
    let snapshot = sample_snapshot();
    assert!(!snapshot.is_empty());
    assert_eq!(snapshot.tree_rows().len(), 6);

    let empty = CatalogSnapshot::new(Vec::new());
    assert!(empty.is_empty());
    assert!(empty.children_code(1, "01").is_none());
    assert!(empty.path(1, "01").is_empty());
}

#[test]
fn json_cache_returns_hits_and_separates_keys() {
    let snapshot = sample_snapshot();
    let key = ResponseKey::Tree { get: false };

    let (body, hit) = snapshot
        .json(key.clone(), || Ok(["a"]))
        .expect("encode phải thành công");
    assert!(!hit);
    assert_eq!(body.len(), 5);

    let (body, hit) = snapshot
        .json(key.clone(), || -> Result<(), ApiError> {
            panic!("cache hit không được gọi load")
        })
        .expect("phải trả cache");
    assert!(hit);
    assert_eq!(body.len(), 5);

    let (body, hit) = snapshot
        .json(ResponseKey::Tree { get: true }, || Ok(["bb"]))
        .expect("khóa khác phải MISS");
    assert!(!hit);
    assert_ne!(body.len(), 5);

    let children = ResponseKey::Children {
        level: 1,
        value: "01".into(),
    };
    assert!(
        snapshot
            .json(children.clone(), || Err::<(), _>(ApiError::not_found()))
            .is_err()
    );
    let (_, hit) = snapshot
        .json(children, || Ok(["c"]))
        .expect("load lại sau lỗi");
    assert!(!hit);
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

    let overflow = ResponseKey::Path {
        level: 1,
        code: "ff".into(),
    };
    let (_, hit) = snapshot.json(overflow, || Ok([2u8; 8])).unwrap();
    assert!(!hit);

    let (_, hit) = snapshot.json(keys[0].clone(), || Ok([3u8; 8])).unwrap();
    assert!(!hit);
}

#[test]
fn json_cache_serves_but_never_caches_oversized_payload() {
    let snapshot = sample_snapshot();

    let oversized = "x".repeat(MAX_TOTAL_BYTES);

    let (body, hit) = snapshot
        .json(ResponseKey::Tree { get: false }, || Ok(oversized.clone()))
        .unwrap();
    assert!(!hit);
    assert_eq!(body.len(), MAX_TOTAL_BYTES + 2);

    let (body, hit) = snapshot
        .json(ResponseKey::Tree { get: false }, || Ok(oversized.clone()))
        .unwrap();
    assert!(!hit);
    assert_eq!(body.len(), MAX_TOTAL_BYTES + 2);
}

#[test]
fn json_cache_evicts_when_total_bytes_overflow() {
    let snapshot = sample_snapshot();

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

    let (_, hit) = snapshot.json(first, || Ok("z".to_owned())).unwrap();
    assert!(!hit);
}
