use super::{
    harness::{self, Harness, code},
    migration,
};
use serde_json::{Value, json};
use sqlx::PgConnection;
use std::fs;

/// Danh mục có lỗi nhập phải giữ nguyên dữ liệu trước giao dịch.
pub(super) async fn check_failed_import(
    h: &Harness,
    db: &mut PgConnection,
    v1: &[Vec<Value>; 3],
    v2: &[Vec<Value>; 2],
) {
    let root = h.scratch.path().join("corrupt");
    let v1_dir = root.join("v1");
    let v2_dir = root.join("v2");

    let ward_v1 = &v1[2][0];
    let district = v1[1]
        .iter()
        .find(|row| row["code"] == ward_v1["parent_code"])
        .unwrap();
    let province_v1 = v1[0]
        .iter()
        .find(|row| row["code"] == district["parent_code"])
        .unwrap();
    let mut ward_v2 = v2[1][0].clone();
    let mut province_v2 = v2[0]
        .iter()
        .find(|row| row["code"] == ward_v2["parent_code"])
        .unwrap()
        .clone();
    province_v2["reported_child_count"] = json!(1);
    for (dir, files, rows) in [
        (
            &v1_dir,
            migration::V1_FILES.as_slice(),
            &[province_v1, district, ward_v1][..],
        ),
        (
            &v2_dir,
            migration::V2_FILES.as_slice(),
            &[&province_v2, &ward_v2][..],
        ),
    ] {
        fs::create_dir_all(dir).unwrap();
        for (file, row) in files.iter().zip(rows) {
            harness::write_fixture(dir, file, row);
        }
    }

    // Each import replaces its catalog, but v1 may commit before a v2 failure.
    let v1_image = "SELECT jsonb_agg(u ORDER BY id) FROM administrative_units_v1 u";
    let v2_image = "SELECT jsonb_build_array(
         (SELECT jsonb_agg(u ORDER BY id) FROM administrative_units_v2 u),
         (SELECT jsonb_agg(p ORDER BY unit_id) FROM province_details_v2 p),
         (SELECT jsonb_agg(w ORDER BY unit_id) FROM ward_details_v2 w),
         (SELECT jsonb_agg(d ORDER BY id) FROM legal_documents_v2 d))";
    let before_v1 = migration::database_image(db, v1_image).await;
    let before_v2 = migration::database_image(db, v2_image).await;

    for (dir, file, original, field, value) in [
        (
            &v1_dir,
            migration::V1_FILES[0],
            province_v1,
            "parent_code",
            Some(json!("01")),
        ),
        (
            &v1_dir,
            migration::V1_FILES[0],
            province_v1,
            "parent_code",
            None,
        ),
        (
            &v1_dir,
            migration::V1_FILES[2],
            ward_v1,
            "parent_code",
            Some(json!("999")),
        ),
        (
            &v1_dir,
            migration::V1_FILES[2],
            ward_v1,
            "slug",
            Some(json!("stale-slug")),
        ),
        (&v1_dir, migration::V1_FILES[2], ward_v1, "slug", None),
        (
            &v2_dir,
            migration::V2_FILES[0],
            &province_v2,
            "parent_code",
            None,
        ),
        (
            &v2_dir,
            migration::V2_FILES[0],
            &province_v2,
            "slug",
            Some(json!("stale-slug")),
        ),
        (
            &v2_dir,
            migration::V2_FILES[1],
            &ward_v2,
            "parent_code",
            Some(json!("99")),
        ),
        (
            &v2_dir,
            migration::V2_FILES[1],
            &ward_v2,
            "slug",
            Some(json!("stale-slug")),
        ),
        (&v2_dir, migration::V2_FILES[1], &ward_v2, "slug", None),
        (
            &v2_dir,
            migration::V2_FILES[1],
            &ward_v2,
            "reported_population",
            None,
        ),
    ] {
        let mut invalid = original.clone();
        let missing = value.is_none();
        if let Some(value) = value {
            invalid[field] = value;
        } else {
            invalid.as_object_mut().unwrap().remove(field).unwrap();
        }
        harness::write_fixture(dir, file, &invalid);
        let failed = h.catalog("import-all", &root, 1).await;
        let diagnostic = String::from_utf8_lossy(&failed.stderr);
        assert!(diagnostic.contains(file), "{}: {diagnostic}", dir.display());
        if field == "slug" || missing {
            assert!(diagnostic.contains(field), "{file}: {diagnostic}");
        }
        if field == "slug" && !missing {
            assert!(diagnostic.contains(code(original)), "{file}: {diagnostic}");
        }
        if dir == &v1_dir {
            assert_eq!(
                migration::database_image(db, v1_image).await,
                before_v1,
                "{file}: failed import changed v1"
            );
        }
        assert_eq!(
            migration::database_image(db, v2_image).await,
            before_v2,
            "{file}: failed import changed v2"
        );
        harness::write_fixture(dir, file, original);
    }

    ward_v2["postal_code"] = json!("00000");
    ward_v2["source_citation"] = json!("acceptance failed import only");
    harness::write_fixture(&v2_dir, migration::V2_FILES[1], &ward_v2);
    migration::execute(db, "ALTER TABLE ward_details_v2 ADD CONSTRAINT acceptance_import_postal_check CHECK (postal_code <> '00000') NOT VALID").await;
    let failed = h.catalog("import-all", &root, 1).await;
    let diagnostic = String::from_utf8_lossy(&failed.stderr);
    assert!(
        diagnostic.contains("acceptance_import_postal_check"),
        "{diagnostic}"
    );
    assert_eq!(migration::database_image(db, v2_image).await, before_v2);
    migration::execute(
        db,
        "ALTER TABLE ward_details_v2 DROP CONSTRAINT acceptance_import_postal_check",
    )
    .await;
}

/// Xuất lần nữa vào cùng thư mục không được ghi đè dữ liệu đã công bố.
pub(super) async fn check_export(h: &Harness, v1: &[Vec<Value>; 3], v2: &[Vec<Value>; 2]) {
    let export = h.scratch.path().join("export");
    h.catalog("export", &export, 0).await;
    let files = [
        export.join("v1").join("provinces.json"),
        export.join("v1").join("districts.json"),
        export.join("v1").join("wards.json"),
        export.join("v2").join("provinces.json"),
        export.join("v2").join("wards.json"),
    ];
    let before = files.each_ref().map(|file| fs::read(file).unwrap());
    h.catalog("export", &export, 1).await;
    assert_eq!(files.each_ref().map(|file| fs::read(file).unwrap()), before);
    for (version, files, rows) in [
        ("v1", migration::V1_FILES.as_slice(), v1.as_slice()),
        ("v2", migration::V2_FILES.as_slice(), v2.as_slice()),
    ] {
        let dir = export.join(version);
        for (file, expected) in files.iter().zip(rows) {
            harness::assert_rows(file, &harness::read_rows(&dir.join(file)), expected);
        }
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort_unstable();
        let mut expected = files.to_vec();
        expected.sort_unstable();
        assert_eq!(names, expected, "{version}: unexpected export files");
    }
}
