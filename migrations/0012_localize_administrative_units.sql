SET LOCAL lock_timeout = '5s';

ALTER TABLE public.unit_types
    ADD COLUMN label_en text,
    ADD COLUMN name_suffix_en text;

UPDATE public.unit_types AS t
SET label_en = labels.label, name_suffix_en = labels.suffix
FROM (VALUES
    ('province', 'Province', NULL),
    ('central_city', 'Centrally Governed City', 'City'),
    ('district', 'District', NULL),
    ('urban_district', 'Urban District', 'District'),
    ('town', 'Town', NULL),
    ('provincial_city', 'Provincial City', 'City'),
    ('municipal_city', 'Municipal City', 'City'),
    ('commune', 'Commune', NULL),
    ('ward', 'Ward', NULL),
    ('township', 'Township', NULL),
    ('special_zone', 'Special Zone', NULL)
) AS labels(key, label, suffix)
WHERE t.key = labels.key;

ALTER TABLE public.unit_types
    ALTER COLUMN label_en SET NOT NULL,
    ADD CHECK (btrim(label_en) <> '');

CREATE FUNCTION public.administrative_unit_name_en(unit_name text, type_key text)
RETURNS text
LANGUAGE sql
IMMUTABLE STRICT PARALLEL SAFE
RETURN normalize(regexp_replace(
    translate(normalize(
        CASE WHEN type_key = 'central_city' AND starts_with(unit_name, 'TP. ')
             THEN substr(unit_name, 5) ELSE unit_name END,
        NFD
    ), 'Đđ', 'Dd') COLLATE "C",
    U&'[\0300-\036F]', '', 'g'
), NFC);

ALTER TABLE public.administrative_units_v1
    ADD COLUMN name_en text GENERATED ALWAYS AS (public.administrative_unit_name_en(name, type)) STORED NOT NULL;

ALTER TABLE public.administrative_units_v2
    ADD COLUMN name_en text GENERATED ALWAYS AS (public.administrative_unit_name_en(name, type)) STORED NOT NULL;
