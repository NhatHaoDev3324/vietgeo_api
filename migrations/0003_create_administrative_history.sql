CREATE TABLE administrative_mappings (
    dataset_version_id BIGINT NOT NULL REFERENCES dataset_versions,
    source_row_number INTEGER NOT NULL CHECK (source_row_number > 0),
    level SMALLINT NOT NULL CHECK (level IN (1, 2)),
    from_unit_id BIGINT,
    to_unit_id BIGINT NOT NULL,
    scope_text TEXT NOT NULL,
    source_until_on DATE,
    unresolved_name TEXT CHECK (btrim(unresolved_name) <> ''),
    unresolved_district_name TEXT,
    unresolved_province_name TEXT,
    unresolved_catalog_name TEXT,
    from_catalog TEXT GENERATED ALWAYS AS ('legacy'::text) STORED,
    to_catalog TEXT GENERATED ALWAYS AS ('current'::text) STORED,
    PRIMARY KEY (dataset_version_id, source_row_number),
    FOREIGN KEY (dataset_version_id, from_unit_id, from_catalog, level)
        REFERENCES administrative_units (dataset_version_id, id, catalog, level),
    FOREIGN KEY (dataset_version_id, to_unit_id, to_catalog, level)
        REFERENCES administrative_units (dataset_version_id, id, catalog, level),
    CHECK ((from_unit_id IS NULL AND unresolved_name IS NOT NULL) OR
           (from_unit_id IS NOT NULL AND num_nonnulls(unresolved_name, unresolved_district_name,
                                                     unresolved_province_name, unresolved_catalog_name) = 0))
);
CREATE UNIQUE INDEX administrative_mappings_resolved_idx
    ON administrative_mappings (dataset_version_id, from_unit_id, to_unit_id, scope_text) WHERE from_unit_id IS NOT NULL;
CREATE UNIQUE INDEX administrative_mappings_unresolved_idx
    ON administrative_mappings (dataset_version_id, to_unit_id, scope_text, unresolved_name,
        unresolved_district_name, unresolved_province_name, unresolved_catalog_name)
    NULLS NOT DISTINCT WHERE from_unit_id IS NULL;
CREATE INDEX administrative_mappings_target_idx ON administrative_mappings (dataset_version_id, to_unit_id);

CREATE TABLE administrative_change_events (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('merge', 'split', 'rename', 'boundary_adjustment', 'reclassification')),
    effective_on DATE NOT NULL,
    legal_document_id BIGINT NOT NULL REFERENCES legal_documents,
    evidence_url TEXT NOT NULL CHECK (btrim(evidence_url) <> ''),
    description TEXT
);

CREATE TABLE administrative_change_edges (
    event_id BIGINT NOT NULL REFERENCES administrative_change_events,
    before_unit_id BIGINT NOT NULL REFERENCES administrative_units,
    after_unit_id BIGINT NOT NULL REFERENCES administrative_units,
    PRIMARY KEY (event_id, before_unit_id, after_unit_id),
    CHECK (before_unit_id <> after_unit_id)
);
CREATE INDEX administrative_change_edges_before_idx ON administrative_change_edges (before_unit_id);
CREATE INDEX administrative_change_edges_after_idx ON administrative_change_edges (after_unit_id);
