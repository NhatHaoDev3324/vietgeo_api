SET LOCAL lock_timeout = '5s';
LOCK TABLE public.administrative_units_v1, public.administrative_units_v2 IN ACCESS EXCLUSIVE MODE;

ALTER TABLE public.administrative_units_v1
    ADD COLUMN id BIGINT GENERATED ALWAYS AS IDENTITY,
    ADD COLUMN parent_id BIGINT;

-- Resolve the existing code-based relationships before removing their columns.
UPDATE public.administrative_units_v1 AS child
SET parent_id = parent.id
FROM public.administrative_units_v1 AS parent
WHERE (parent.level, parent.code) = (child.parent_level, child.parent_code);

-- Replacing the old parent column also removes its dependent indexes.
ALTER TABLE public.administrative_units_v1
    DROP CONSTRAINT administrative_units_v1_parent_level_parent_code_fkey,
    DROP CONSTRAINT administrative_units_v1_pkey,
    DROP CONSTRAINT administrative_units_v1_shape_check,
    DROP COLUMN parent_code,
    DROP COLUMN parent_level,
    ADD COLUMN parent_level SMALLINT GENERATED ALWAYS AS (CASE level WHEN 2 THEN 1 WHEN 3 THEN 2 END) STORED,
    ADD PRIMARY KEY (id),
    ADD UNIQUE (id, level),
    ADD UNIQUE (level, code),
    ADD CONSTRAINT administrative_units_v1_shape_check CHECK (
        (level = 1 AND code ~ '^[0-9]{2}$' AND parent_id IS NULL) OR
        (level = 2 AND code ~ '^[0-9]{3}$' AND parent_id IS NOT NULL) OR
        (level = 3 AND code ~ '^[0-9]{5}$' AND parent_id IS NOT NULL)
    ),
    ADD CONSTRAINT administrative_units_v1_parent_fkey FOREIGN KEY (parent_id, parent_level)
        REFERENCES public.administrative_units_v1 (id, level);

CREATE INDEX administrative_units_v1_parent_idx
    ON public.administrative_units_v1 (parent_id, code) WHERE parent_id IS NOT NULL;

-- Both catalogs now derive the parent level the same way, including NULL at the root.
ALTER TABLE public.administrative_units_v2
    DROP CONSTRAINT administrative_units_v2_parent_fkey,
    DROP COLUMN parent_level,
    ADD COLUMN parent_level SMALLINT GENERATED ALWAYS AS (CASE level WHEN 2 THEN 1 WHEN 3 THEN 2 END) STORED,
    ADD CONSTRAINT administrative_units_v2_parent_fkey FOREIGN KEY (parent_id, parent_level)
        REFERENCES public.administrative_units_v2 (id, level);
