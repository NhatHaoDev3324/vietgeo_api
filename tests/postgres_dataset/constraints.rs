use sqlx::{Connection, PgConnection};

/// Kiểm tra các ràng buộc và chỉ mục của hai danh mục.
pub(super) async fn check_constraints(db: &mut PgConnection) {
    for (label, statement, state) in [
        (
            "v2 name not null",
            "UPDATE administrative_units_v2 SET name = NULL WHERE level = 2",
            "23502",
        ),
        (
            "v2 full name not null",
            "UPDATE administrative_units_v2 SET full_name = NULL WHERE level = 2",
            "23502",
        ),
        (
            "v2 base name prefix",
            "UPDATE administrative_units_v2 SET name = 'Phường Phường Mẫu', full_name = 'Phường Phường Phường Mẫu' WHERE code = '00008'",
            "23514",
        ),
        (
            "v2 full name mismatch",
            "UPDATE administrative_units_v2 SET full_name = 'Xã Mẫu' WHERE code = '00008'",
            "23514",
        ),
        (
            "v2 code format",
            "UPDATE administrative_units_v2 SET code = '08' WHERE code = '00008'",
            "23514",
        ),
        (
            "v2 ward parent required",
            "UPDATE administrative_units_v2 SET parent_code = NULL WHERE code = '00008'",
            "23514",
        ),
        (
            "v2 orphan parent",
            "UPDATE administrative_units_v2 SET parent_code = '99' WHERE code = '00008'",
            "23503",
        ),
        (
            "v2 unique level and code",
            "UPDATE administrative_units_v2 SET code = '20333' WHERE code = '00008'",
            "23505",
        ),
        (
            "v2 identity primary key",
            "INSERT INTO administrative_units_v2 (id, level, code, name, full_name, type)
            OVERRIDING SYSTEM VALUE SELECT id, 1, '02', 'Kiểm tra', 'Tỉnh Kiểm tra', 'province'
            FROM administrative_units_v2 WHERE level = 1 AND code = '01'",
            "23505",
        ),
        (
            "v2 ward profile level FK",
            "UPDATE ward_details_v2 SET unit_id = (SELECT id FROM administrative_units_v2 WHERE level = 1 AND code = '00') WHERE unit_id = (SELECT id FROM administrative_units_v2 WHERE code = '00008')",
            "23503",
        ),
        (
            "v2 ward document FK",
            "UPDATE ward_details_v2 SET legal_document_id = -1",
            "23503",
        ),
        (
            "v2 area must be positive",
            "UPDATE ward_details_v2 SET area_km2 = 0",
            "23514",
        ),
        (
            "v1 unique level and code",
            "INSERT INTO administrative_units_v1 (level, code, name, full_name, type, parent_code)
             VALUES (3, '00000', 'Lặp', 'Xã Lặp', 'commune', '000')",
            "23505",
        ),
        (
            "v1 orphan parent",
            "UPDATE administrative_units_v1 SET parent_code = '999' WHERE code = '00000'",
            "23503",
        ),
        (
            "v1 rejects v2-only type",
            "UPDATE administrative_units_v1 SET type = 'special_zone' WHERE code = '00000'",
            "23503",
        ),
        (
            "v1 district type cannot be used for a ward",
            "UPDATE administrative_units_v1 SET type = 'district' WHERE code = '00000'",
            "23503",
        ),
        (
            "v2 rejects v1-only type",
            "UPDATE administrative_units_v2 SET type = 'district' WHERE code = '00'",
            "23503",
        ),
        (
            "v1 references its level in the shared dictionary",
            "UPDATE unit_types SET level_v1 = 2 WHERE key = 'commune'",
            "23503",
        ),
        (
            "v2 references its level in the shared dictionary",
            "UPDATE unit_types SET level_v2 = 1 WHERE key = 'commune'",
            "23503",
        ),
    ] {
        let mut tx = db.begin().await.unwrap();
        let result = sqlx::query(statement).execute(&mut *tx).await;
        tx.rollback().await.unwrap();
        let error = result.expect_err(label);
        assert_eq!(
            error.as_database_error().and_then(|e| e.code()).as_deref(),
            Some(state),
            "{label}: {error}"
        );
    }

    for (table, child, wrong_level_parent) in [
        ("administrative_units_v1", "00000", "00"),
        ("administrative_units_v2", "00008", "20333"),
    ] {
        let mut tx = db.begin().await.unwrap();
        let result = sqlx::query(&format!(
            "UPDATE {table} SET parent_code = $1 WHERE code = $2"
        ))
        .bind(wrong_level_parent)
        .bind(child)
        .execute(&mut *tx)
        .await;
        tx.rollback().await.unwrap();
        let error =
            result.expect_err("must reject a parent code that only exists at another level");
        assert!(
            matches!(
                error.as_database_error().and_then(|e| e.code()).as_deref(),
                Some("23503" | "23514")
            ),
            "{table}: wrong-level parent: {error}"
        );
    }

    let indexes: Vec<(String, Vec<String>)> = sqlx::query_as(
        "SELECT t.relname::text, array_agg(a.attname::text ORDER BY k.ordinality)
         FROM pg_index i JOIN pg_class t ON t.oid = i.indrelid
         JOIN pg_namespace n ON n.oid = t.relnamespace
         CROSS JOIN LATERAL unnest(i.indkey) WITH ORDINALITY AS k(attnum, ordinality)
         JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = k.attnum
         WHERE n.nspname = 'public' AND i.indisvalid AND k.ordinality <= i.indnkeyatts
         GROUP BY t.relname, i.indexrelid",
    )
    .fetch_all(db)
    .await
    .unwrap();
    for (table, columns) in [
        ("administrative_units_v2", &["level", "code"][..]),
        ("administrative_units_v1", &["level", "code"]),
        ("ward_details_v2", &["legal_document_id"]),
    ] {
        assert!(
            indexes.iter().any(|(t, keys)| {
                t == table && keys.iter().map(String::as_str).eq(columns.iter().copied())
            }),
            "missing index on {table} {columns:?}"
        );
    }
    for table in ["administrative_units_v1", "administrative_units_v2"] {
        assert!(
            indexes.iter().any(|(t, keys)| {
                t == table
                    && match keys.as_slice() {
                        [parent, code] => parent == "parent_code" && code == "code",
                        [level, parent, code] => {
                            level == "parent_level" && parent == "parent_code" && code == "code"
                        }
                        _ => false,
                    }
            }),
            "missing child lookup index on {table}"
        );
    }
}

/// Slug normalization must stay stable when a Vietnamese name is edited.
pub(super) async fn check_slug_updates(db: &mut PgConnection) {
    let mut tx = db.begin().await.unwrap();
    for table in ["administrative_units_v1", "administrative_units_v2"] {
        let updated: Vec<(String, String)> = sqlx::query_as(&format!(
            "UPDATE {table} SET name = $1 WHERE level = 1 AND code IN ('01', '04') RETURNING name_en, slug"
        ))
        .bind(" -- Đa\u{306}\u{323}k!\t  LẮK.& -- ")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
        let expected = (" -- Dak!\t  LAK.& -- ".to_owned(), "dak-lak".to_owned());
        assert_eq!(updated, [expected.clone(), expected], "{table}");
    }
    tx.rollback().await.unwrap();
}
