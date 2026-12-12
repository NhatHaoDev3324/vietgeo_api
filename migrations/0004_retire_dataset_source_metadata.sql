-- Published snapshots and their historical hashes are immutable. New snapshots
-- omit these legacy fields; do not rewrite previously published records.
ALTER TABLE dataset_versions
    ALTER COLUMN source_repository_url DROP NOT NULL,
    ALTER COLUMN source_url DROP NOT NULL,
    ALTER COLUMN license DROP NOT NULL,
    ALTER COLUMN attribution DROP NOT NULL;

ALTER TABLE administrative_units
    DROP CONSTRAINT administrative_units_check1,
    ADD CONSTRAINT administrative_units_catalog_shape_check CHECK (
        (catalog = 'current' AND type_key IS NOT NULL AND
         num_nonnulls(old_province_name, old_district_name, old_catalog_name, source_until_on) = 0 AND
         ((level = 1 AND full_name IS NOT NULL AND parent_id IS NULL) OR
          (level = 2 AND full_name IS NULL AND parent_id IS NOT NULL))) OR
        (catalog = 'legacy' AND num_nonnulls(full_name, type_key, source_url, parent_id) = 0)
    );
