SET LOCAL lock_timeout = '5s';

CREATE FUNCTION public.administrative_unit_slug(unit_name text)
RETURNS text
LANGUAGE sql
IMMUTABLE STRICT PARALLEL SAFE
RETURN trim(BOTH '-' FROM regexp_replace(
    regexp_replace(
        lower(translate(normalize(unit_name, NFD), 'Đđ', 'Dd') COLLATE "C"),
        '[^a-z0-9[:space:]-]', '', 'g'
    ),
    '[[:space:]-]+', '-', 'g'
));

ALTER TABLE public.administrative_units_v1
    ADD COLUMN slug text GENERATED ALWAYS AS (public.administrative_unit_slug(name)) STORED NOT NULL;

ALTER TABLE public.administrative_units_v2
    ADD COLUMN slug text GENERATED ALWAYS AS (public.administrative_unit_slug(name)) STORED NOT NULL;
