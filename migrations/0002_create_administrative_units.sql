CREATE TABLE administrative_types (
    key TEXT PRIMARY KEY,
    level SMALLINT NOT NULL CHECK (level IN (1, 2)),
    source_label TEXT NOT NULL,
    UNIQUE (key, level),
    UNIQUE (level, source_label)
);
INSERT INTO administrative_types (key, level, source_label) VALUES
    ('province', 1, 'Tỉnh'), ('central_city', 1, 'Thành phố'),
    ('commune', 2, 'Xã'), ('ward', 2, 'Phường'), ('special_zone', 2, 'Đặc khu');

CREATE TABLE administrative_units (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    dataset_version_id BIGINT NOT NULL REFERENCES dataset_versions,
    catalog TEXT NOT NULL CHECK (catalog IN ('current', 'legacy')),
    level SMALLINT NOT NULL CHECK (level IN (1, 2)),
    code TEXT NOT NULL CHECK ((level = 1 AND code ~ '^[0-9]{2}$') OR (level = 2 AND code ~ '^[0-9]{5}$')),
    name TEXT NOT NULL CHECK (btrim(name) <> ''),
    full_name TEXT CHECK (btrim(full_name) <> ''),
    type_key TEXT,
    source_url TEXT CHECK (btrim(source_url) <> ''),
    parent_id BIGINT,
    old_province_name TEXT,
    old_district_name TEXT,
    old_catalog_name TEXT,
    source_until_on DATE,
    parent_catalog TEXT GENERATED ALWAYS AS ('current'::text) STORED,
    parent_level SMALLINT GENERATED ALWAYS AS (1::smallint) STORED,
    UNIQUE (dataset_version_id, id, catalog, level),
    FOREIGN KEY (type_key, level) REFERENCES administrative_types (key, level),
    FOREIGN KEY (dataset_version_id, parent_id, parent_catalog, parent_level)
        REFERENCES administrative_units (dataset_version_id, id, catalog, level),
    CHECK (
        (catalog = 'current' AND type_key IS NOT NULL AND source_url IS NOT NULL AND
         num_nonnulls(old_province_name, old_district_name, old_catalog_name, source_until_on) = 0 AND
         ((level = 1 AND full_name IS NOT NULL AND parent_id IS NULL) OR
          (level = 2 AND full_name IS NULL AND parent_id IS NOT NULL))) OR
        (catalog = 'legacy' AND num_nonnulls(full_name, type_key, source_url, parent_id) = 0)
    )
);
CREATE UNIQUE INDEX administrative_units_current_code_idx
    ON administrative_units (dataset_version_id, level, code) WHERE catalog = 'current';
CREATE UNIQUE INDEX administrative_units_legacy_code_idx
    ON administrative_units (dataset_version_id, level, code, source_until_on) NULLS NOT DISTINCT WHERE catalog = 'legacy';
CREATE INDEX administrative_units_current_parent_idx
    ON administrative_units (dataset_version_id, parent_id, code) WHERE catalog = 'current' AND parent_id IS NOT NULL;
CREATE INDEX administrative_units_current_name_idx
    ON administrative_units (dataset_version_id, level, lower(name), id) WHERE catalog = 'current';

CREATE TABLE province_profiles (
    unit_id BIGINT PRIMARY KEY,
    dataset_version_id BIGINT NOT NULL,
    catalog TEXT GENERATED ALWAYS AS ('current'::text) STORED,
    level SMALLINT GENERATED ALWAYS AS (1::smallint) STORED,
    reported_ward_count INTEGER NOT NULL CHECK (reported_ward_count >= 0),
    FOREIGN KEY (dataset_version_id, unit_id, catalog, level)
        REFERENCES administrative_units (dataset_version_id, id, catalog, level)
);

CREATE TABLE legal_documents (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    citation TEXT UNIQUE NOT NULL CHECK (btrim(citation) <> '')
);

CREATE TABLE ward_profiles (
    unit_id BIGINT PRIMARY KEY,
    dataset_version_id BIGINT NOT NULL,
    catalog TEXT GENERATED ALWAYS AS ('current'::text) STORED,
    level SMALLINT GENERATED ALWAYS AS (2::smallint) STORED,
    postal_code TEXT NOT NULL CHECK (postal_code ~ '^[0-9]{5}$'),
    area_km2 NUMERIC NOT NULL CHECK (area_km2 > 0 AND area_km2 < 'Infinity'::numeric),
    reported_population BIGINT CHECK (reported_population >= 0),
    legal_document_id BIGINT NOT NULL REFERENCES legal_documents,
    FOREIGN KEY (dataset_version_id, unit_id, catalog, level)
        REFERENCES administrative_units (dataset_version_id, id, catalog, level)
);
