SET LOCAL lock_timeout = '5s';

CREATE TABLE public.administrative_conversion_sources (
    id text PRIMARY KEY CHECK (btrim(id) <> ''),
    title text NOT NULL CHECK (btrim(title) <> ''),
    url text NOT NULL CHECK (url LIKE 'https://_%')
);

-- Snapshot identities keep the evidence independent of the catalog importer's
-- delete/reinsert cycle. API joins also check these identities, not just codes.
CREATE TABLE public.administrative_conversion_units (
    catalog smallint NOT NULL CHECK (catalog IN (1, 2)),
    level smallint NOT NULL,
    code text NOT NULL,
    full_name text NOT NULL CHECK (btrim(full_name) <> ''),
    province_code text NOT NULL CHECK (province_code COLLATE "C" ~ '^[0-9]{2}$'),
    district_code text CHECK (district_code COLLATE "C" ~ '^[0-9]{3}$'),
    has_gap boolean NOT NULL DEFAULT false,
    PRIMARY KEY (catalog, code),
    CHECK (
        (level = 1 AND code = province_code AND district_code IS NULL) OR
        (catalog = 1 AND level = 2 AND district_code IS NOT NULL AND code = district_code) OR
        (catalog = 1 AND level = 3 AND code COLLATE "C" ~ '^[0-9]{5}$' AND district_code IS NOT NULL) OR
        (catalog = 2 AND level = 2 AND code COLLATE "C" ~ '^[0-9]{5}$' AND district_code IS NULL)
    )
);

CREATE TABLE public.administrative_conversion_edges (
    old_catalog smallint GENERATED ALWAYS AS (1) STORED,
    new_catalog smallint GENERATED ALWAYS AS (2) STORED,
    old_code text NOT NULL,
    new_code text NOT NULL,
    relationship text NOT NULL CHECK (relationship IN ('merged', 'split', 'renamed', 'adjusted', 'unchanged', 'reclassified')),
    scope text NOT NULL CHECK (scope IN ('whole', 'partial')),
    source_id text NOT NULL REFERENCES public.administrative_conversion_sources (id),
    reference text NOT NULL CHECK (btrim(reference) <> ''),
    note text NOT NULL CHECK (btrim(note) <> ''),
    effective_on date NOT NULL,
    PRIMARY KEY (old_code, new_code),
    FOREIGN KEY (old_catalog, old_code) REFERENCES public.administrative_conversion_units (catalog, code),
    FOREIGN KEY (new_catalog, new_code) REFERENCES public.administrative_conversion_units (catalog, code)
);

CREATE INDEX administrative_conversion_edges_reverse_idx
    ON public.administrative_conversion_edges (new_code, old_code);
