-- Take a verified PostgreSQL backup before upgrading an existing database.
-- Serialize against the legacy importer and lock the catalog before validating it.
SELECT pg_advisory_xact_lock(382758176239285001::bigint);
LOCK TABLE dataset_state, administrative_units, province_profiles, ward_profiles, legal_documents
    IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
    active_id BIGINT := (SELECT active_dataset_version_id FROM dataset_state WHERE singleton);
BEGIN
    IF active_id IS NULL AND EXISTS (SELECT FROM administrative_units) THEN
        RAISE check_violation USING MESSAGE = 'cannot select the current catalog from the legacy dataset state';
    END IF;
    IF active_id IS NOT NULL AND NOT EXISTS (
        SELECT FROM administrative_units WHERE dataset_version_id = active_id AND level = 2
    ) THEN
        RAISE check_violation USING MESSAGE = 'the current catalog has no wards';
    END IF;
    IF EXISTS (
        SELECT
        FROM administrative_units u
        JOIN administrative_types t ON (t.key, t.level) = (u.type_key, u.level)
        WHERE u.dataset_version_id = active_id AND u.level = 2
          AND (NOT starts_with(u.name, t.source_label || ' ')
               OR substr(u.name, length(t.source_label) + 2) !~ '^[^[:space:]](.*[^[:space:]])?$'
               OR substr(u.name, length(t.source_label) + 2) ~* '^(Phường|Xã|Đặc khu|Thị trấn)[[:space:]]')
    ) THEN
        RAISE check_violation USING MESSAGE = 'cannot normalize a ward name without its known administrative prefix';
    END IF;
    IF EXISTS (
        SELECT
        FROM administrative_units u LEFT JOIN ward_profiles w ON w.unit_id = u.id
        WHERE u.dataset_version_id = active_id AND u.level = 2 AND w.unit_id IS NULL
    ) OR EXISTS (
        SELECT
        FROM administrative_units u LEFT JOIN province_profiles p ON p.unit_id = u.id
        LEFT JOIN (
            SELECT parent_id, count(*) AS ward_count FROM administrative_units
            WHERE dataset_version_id = active_id AND level = 2 GROUP BY parent_id
        ) counts ON counts.parent_id = u.id
        WHERE u.dataset_version_id = active_id AND u.level = 1
          AND p.reported_ward_count IS DISTINCT FROM COALESCE(counts.ward_count, 0)
    ) THEN
        RAISE check_violation USING MESSAGE = 'the current catalog has missing or inconsistent profiles';
    END IF;
END;
$$;

DELETE FROM ward_profiles WHERE dataset_version_id IS DISTINCT FROM (
    SELECT active_dataset_version_id FROM dataset_state WHERE singleton
);
DELETE FROM province_profiles WHERE dataset_version_id IS DISTINCT FROM (
    SELECT active_dataset_version_id FROM dataset_state WHERE singleton
);
DELETE FROM administrative_units WHERE dataset_version_id IS DISTINCT FROM (
    SELECT active_dataset_version_id FROM dataset_state WHERE singleton
);
DELETE FROM legal_documents d WHERE NOT EXISTS (
    SELECT FROM ward_profiles w WHERE w.legal_document_id = d.id
);

ALTER TABLE ward_profiles DROP CONSTRAINT ward_profiles_unit_fkey, DROP COLUMN dataset_version_id;
ALTER TABLE province_profiles DROP CONSTRAINT province_profiles_unit_fkey, DROP COLUMN dataset_version_id;
ALTER TABLE administrative_units
    DROP CONSTRAINT administrative_units_parent_fkey,
    DROP CONSTRAINT administrative_units_shape_check,
    DROP COLUMN dataset_version_id,
    DROP COLUMN source_url;

UPDATE administrative_units u
SET full_name = u.name, name = substr(u.name, length(t.source_label) + 2)
FROM administrative_types t
WHERE u.level = 2 AND (t.key, t.level) = (u.type_key, u.level);

ALTER TABLE administrative_units
    ALTER COLUMN full_name SET NOT NULL,
    ADD UNIQUE (level, code),
    ADD UNIQUE (id, level),
    ADD CONSTRAINT administrative_units_shape_check CHECK (
        (level = 1 AND parent_id IS NULL) OR (level = 2 AND parent_id IS NOT NULL)
    ),
    ADD CONSTRAINT administrative_units_ward_name_check CHECK (
        level <> 2 OR (
            name ~ '^[^[:space:]](.*[^[:space:]])?$'
            AND name !~* '^(Phường|Xã|Đặc khu|Thị trấn)[[:space:]]'
            AND full_name = (CASE type_key WHEN 'ward' THEN 'Phường ' WHEN 'commune' THEN 'Xã '
                             WHEN 'special_zone' THEN 'Đặc khu ' END) || name
            AND type_key IN ('ward', 'commune', 'special_zone')
        )
    ),
    ADD CONSTRAINT administrative_units_parent_fkey FOREIGN KEY (parent_id, parent_level)
        REFERENCES administrative_units (id, level);
ALTER TABLE province_profiles ADD CONSTRAINT province_profiles_unit_fkey FOREIGN KEY (unit_id, level)
    REFERENCES administrative_units (id, level) ON DELETE CASCADE;
ALTER TABLE ward_profiles ADD CONSTRAINT ward_profiles_unit_fkey FOREIGN KEY (unit_id, level)
    REFERENCES administrative_units (id, level) ON DELETE CASCADE;

CREATE INDEX administrative_units_parent_idx ON administrative_units (parent_id, code) WHERE parent_id IS NOT NULL;
CREATE INDEX ward_profiles_document_idx ON ward_profiles (legal_document_id);
CREATE INDEX pre_merge_units_parent_fk_idx ON pre_merge_units (parent_level, parent_code) WHERE parent_code IS NOT NULL;

DROP TABLE dataset_import_runs, dataset_files, dataset_state, dataset_versions;
