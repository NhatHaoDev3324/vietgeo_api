CREATE TABLE dataset_versions (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version_key TEXT UNIQUE NOT NULL CHECK (btrim(version_key) <> ''),
    format_version TEXT NOT NULL CHECK (btrim(format_version) <> ''),
    source_repository_url TEXT NOT NULL CHECK (btrim(source_repository_url) <> ''),
    source_url TEXT NOT NULL CHECK (btrim(source_url) <> ''),
    license TEXT NOT NULL CHECK (btrim(license) <> ''),
    attribution TEXT NOT NULL CHECK (btrim(attribution) <> ''),
    built_on DATE NOT NULL,
    law_coverage_through DATE NOT NULL CHECK (law_coverage_through <= built_on),
    effective_on DATE,
    effective_source_url TEXT CHECK (btrim(effective_source_url) <> ''),
    content_sha256 BYTEA UNIQUE NOT NULL CHECK (octet_length(content_sha256) = 32),
    imported_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((effective_on IS NULL) = (effective_source_url IS NULL))
);

CREATE TABLE dataset_files (
    dataset_version_id BIGINT NOT NULL REFERENCES dataset_versions,
    relative_path TEXT NOT NULL,
    byte_count BIGINT NOT NULL CHECK (byte_count >= 0),
    row_count INTEGER CHECK (row_count >= 0),
    sha256 BYTEA NOT NULL CHECK (octet_length(sha256) = 32),
    PRIMARY KEY (dataset_version_id, relative_path)
);

CREATE TABLE dataset_state (
    singleton BOOLEAN PRIMARY KEY CHECK (singleton),
    active_dataset_version_id BIGINT REFERENCES dataset_versions
);
INSERT INTO dataset_state (singleton) VALUES (true);

CREATE TABLE dataset_import_runs (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    requested_version_key TEXT NOT NULL,
    input_sha256 BYTEA CHECK (octet_length(input_sha256) = 32),
    base_dataset_version_id BIGINT REFERENCES dataset_versions,
    dataset_version_id BIGINT REFERENCES dataset_versions,
    status TEXT NOT NULL CHECK (status IN ('running', 'succeeded', 'failed', 'skipped')),
    started_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    finished_at TIMESTAMPTZ,
    added_count INTEGER CHECK (added_count >= 0),
    changed_count INTEGER CHECK (changed_count >= 0),
    absent_count INTEGER CHECK (absent_count >= 0),
    unchanged_count INTEGER CHECK (unchanged_count >= 0),
    failure_code TEXT,
    report JSONB NOT NULL DEFAULT '{}',
    CHECK ((finished_at IS NULL) = (status = 'running')),
    CHECK ((failure_code IS NOT NULL) = (status = 'failed')),
    CHECK ((dataset_version_id IS NOT NULL) = (status IN ('succeeded', 'skipped'))),
    CHECK (status NOT IN ('succeeded', 'skipped') OR
           num_nonnulls(added_count, changed_count, absent_count, unchanged_count) = 4),
    CHECK (status <> 'skipped' OR (added_count = 0 AND changed_count = 0 AND absent_count = 0 AND unchanged_count = 0))
);
CREATE INDEX dataset_import_runs_key_started_idx ON dataset_import_runs (requested_version_key, started_at DESC);
