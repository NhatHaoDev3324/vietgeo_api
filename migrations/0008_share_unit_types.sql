SET LOCAL lock_timeout = '5s';

-- The same type can have a different level in each API catalog.
ALTER TABLE public.unit_types_v2 RENAME TO unit_types;
ALTER TABLE public.unit_types RENAME COLUMN level TO level_v2;
ALTER TABLE public.unit_types RENAME CONSTRAINT unit_types_v2_pkey TO unit_types_pkey;
ALTER TABLE public.unit_types RENAME CONSTRAINT unit_types_v2_level_check TO unit_types_level_v2_check;
ALTER TABLE public.unit_types RENAME CONSTRAINT unit_types_v2_key_level_key TO unit_types_key_level_v2_key;
ALTER TABLE public.unit_types RENAME CONSTRAINT unit_types_v2_level_source_label_key TO unit_types_level_v2_source_label_key;

ALTER TABLE public.unit_types
    ALTER COLUMN level_v2 DROP NOT NULL,
    ADD COLUMN level_v1 SMALLINT CHECK (level_v1 IN (1, 2, 3)),
    ADD UNIQUE (key, level_v1);

UPDATE public.unit_types
SET level_v1 = CASE level_v2 WHEN 1 THEN 1 WHEN 2 THEN 3 END
WHERE key IN ('province', 'central_city', 'ward', 'commune');

INSERT INTO public.unit_types (key, level_v1, source_label) VALUES
    ('district', 2, 'Huyện'),
    ('urban_district', 2, 'Quận'),
    ('town', 2, 'Thị xã'),
    ('provincial_city', 2, 'Thành phố'),
    ('municipal_city', 2, 'Thành phố'),
    ('township', 3, 'Thị trấn');

ALTER TABLE public.unit_types ADD CONSTRAINT unit_types_catalog_check
    CHECK (level_v1 IS NOT NULL OR level_v2 IS NOT NULL);

-- Replace the v1 type whitelist with the shared dictionary. Preserve its code
-- widths and hierarchy checks. PostgreSQL retargets the existing v2 FK on rename.
ALTER TABLE public.administrative_units_v1
    DROP CONSTRAINT administrative_units_v1_check,
    ADD CONSTRAINT administrative_units_v1_shape_check CHECK (
        (level = 1 AND code ~ '^[0-9]{2}$' AND parent_code IS NULL) OR
        (level = 2 AND code ~ '^[0-9]{3}$' AND parent_code IS NOT NULL AND parent_code ~ '^[0-9]{2}$') OR
        (level = 3 AND code ~ '^[0-9]{5}$' AND parent_code IS NOT NULL AND parent_code ~ '^[0-9]{3}$')
    ),
    ADD CONSTRAINT administrative_units_v1_type_key_level_fkey
        FOREIGN KEY (type_key, level) REFERENCES public.unit_types (key, level_v1);
