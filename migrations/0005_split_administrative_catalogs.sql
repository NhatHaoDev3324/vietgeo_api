-- Wait for an in-flight publication, which holds the same lock for its session.
SELECT pg_advisory_xact_lock(382758176239285001::bigint);

-- Check under an exclusive lock so no change history can arrive before the drop.
LOCK TABLE administrative_change_edges, administrative_change_events IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM administrative_change_edges)
        OR EXISTS (SELECT 1 FROM administrative_change_events) THEN
        RAISE EXCEPTION USING ERRCODE = '55000',
            MESSAGE = 'administrative change history is not empty',
            HINT = 'Archive and remove change events and edges explicitly before retrying this migration.';
    END IF;
END;
$$;
DROP TABLE administrative_change_edges;
DROP TABLE administrative_change_events;
DROP TABLE administrative_mappings;

DELETE FROM administrative_units WHERE catalog = 'legacy';

-- Drop the foreign keys that depend on the old catalog-qualified unique key first.
ALTER TABLE province_profiles DROP COLUMN catalog;
ALTER TABLE ward_profiles DROP COLUMN catalog;
ALTER TABLE administrative_units
    DROP CONSTRAINT administrative_units_dataset_version_id_parent_id_parent_c_fkey;

ALTER TABLE administrative_units
    DROP COLUMN catalog,
    DROP COLUMN parent_catalog,
    DROP COLUMN old_province_name,
    DROP COLUMN old_district_name,
    DROP COLUMN old_catalog_name,
    DROP COLUMN source_until_on,
    ALTER COLUMN type_key SET NOT NULL,
    ADD CONSTRAINT administrative_units_shape_check CHECK (
        (level = 1 AND full_name IS NOT NULL AND parent_id IS NULL) OR
        (level = 2 AND full_name IS NULL AND parent_id IS NOT NULL)
    ),
    ADD CONSTRAINT administrative_units_version_id_level_key UNIQUE (dataset_version_id, id, level);

ALTER TABLE administrative_units ADD CONSTRAINT administrative_units_parent_fkey
    FOREIGN KEY (dataset_version_id, parent_id, parent_level)
    REFERENCES administrative_units (dataset_version_id, id, level);
ALTER TABLE province_profiles ADD CONSTRAINT province_profiles_unit_fkey
    FOREIGN KEY (dataset_version_id, unit_id, level)
    REFERENCES administrative_units (dataset_version_id, id, level);
ALTER TABLE ward_profiles ADD CONSTRAINT ward_profiles_unit_fkey
    FOREIGN KEY (dataset_version_id, unit_id, level)
    REFERENCES administrative_units (dataset_version_id, id, level);

CREATE UNIQUE INDEX administrative_units_code_idx
    ON administrative_units (dataset_version_id, level, code);
CREATE INDEX administrative_units_parent_idx
    ON administrative_units (dataset_version_id, parent_id, code);
CREATE INDEX administrative_units_name_idx
    ON administrative_units (dataset_version_id, level, lower(name), id);

CREATE TABLE public.pre_merge_units (
    level SMALLINT NOT NULL,
    code TEXT NOT NULL,
    name TEXT NOT NULL CHECK (btrim(name) <> ''),
    full_name TEXT NOT NULL CHECK (btrim(full_name) <> ''),
    type_key TEXT NOT NULL,
    parent_code TEXT,
    parent_level SMALLINT GENERATED ALWAYS AS (CASE level WHEN 2 THEN 1 WHEN 3 THEN 2 END) STORED,
    PRIMARY KEY (level, code),
    FOREIGN KEY (parent_level, parent_code) REFERENCES public.pre_merge_units (level, code) MATCH FULL,
    CHECK (
        (level = 1 AND code ~ '^[0-9]{2}$' AND parent_code IS NULL
            AND type_key IN ('province', 'central_city')) OR
        (level = 2 AND code ~ '^[0-9]{3}$' AND parent_code IS NOT NULL AND parent_code ~ '^[0-9]{2}$'
            AND type_key IN ('district', 'urban_district', 'town', 'provincial_city', 'municipal_city')) OR
        (level = 3 AND code ~ '^[0-9]{5}$' AND parent_code IS NOT NULL AND parent_code ~ '^[0-9]{3}$'
            AND type_key IN ('commune', 'ward', 'township'))
    )
);
CREATE INDEX pre_merge_units_parent_idx ON public.pre_merge_units (level, parent_code, code);
