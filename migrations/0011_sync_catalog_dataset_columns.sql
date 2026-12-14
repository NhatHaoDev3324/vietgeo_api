SET LOCAL lock_timeout = '5s';
LOCK TABLE public.administrative_units_v1, public.administrative_units_v2 IN ACCESS EXCLUSIVE MODE;

ALTER TABLE public.administrative_units_v1 ADD COLUMN parent_code text;
ALTER TABLE public.administrative_units_v2 ADD COLUMN parent_code text;

-- Preserve existing links before replacing the internal ID with the portable code.
UPDATE public.administrative_units_v1 AS child
SET parent_code = parent.code
FROM public.administrative_units_v1 AS parent
WHERE parent.id = child.parent_id;

UPDATE public.administrative_units_v2 AS child
SET parent_code = parent.code
FROM public.administrative_units_v2 AS parent
WHERE parent.id = child.parent_id;

-- Dropping parent_id also removes the old parent indexes.
ALTER TABLE public.administrative_units_v1
    DROP CONSTRAINT administrative_units_v1_parent_fkey,
    DROP CONSTRAINT administrative_units_v1_shape_check,
    DROP CONSTRAINT administrative_units_v1_id_level_key,
    DROP COLUMN parent_id,
    ADD CONSTRAINT administrative_units_v1_shape_check CHECK (
        (level = 1 AND code ~ '^[0-9]{2}$' AND parent_code IS NULL) OR
        (level = 2 AND code ~ '^[0-9]{3}$' AND parent_code IS NOT NULL) OR
        (level = 3 AND code ~ '^[0-9]{5}$' AND parent_code IS NOT NULL)
    ),
    ADD CONSTRAINT administrative_units_v1_parent_fkey FOREIGN KEY (parent_level, parent_code)
        REFERENCES public.administrative_units_v1 (level, code) MATCH FULL;

ALTER TABLE public.administrative_units_v2
    DROP CONSTRAINT administrative_units_v2_parent_fkey,
    DROP CONSTRAINT administrative_units_v2_shape_check,
    DROP COLUMN parent_id,
    ADD CONSTRAINT administrative_units_v2_shape_check CHECK (
        (level = 1 AND parent_code IS NULL) OR (level = 2 AND parent_code IS NOT NULL)
    ),
    ADD CONSTRAINT administrative_units_v2_parent_fkey FOREIGN KEY (parent_level, parent_code)
        REFERENCES public.administrative_units_v2 (level, code) MATCH FULL;

CREATE INDEX administrative_units_v1_parent_idx
    ON public.administrative_units_v1 (parent_code, code) WHERE parent_code IS NOT NULL;
CREATE INDEX administrative_units_v2_parent_idx
    ON public.administrative_units_v2 (parent_code, code) WHERE parent_code IS NOT NULL;

ALTER TABLE public.administrative_units_v1 RENAME COLUMN type_key TO type;
ALTER TABLE public.administrative_units_v2 RENAME COLUMN type_key TO type;
ALTER TABLE public.administrative_units_v1 RENAME CONSTRAINT administrative_units_v1_type_key_level_fkey TO administrative_units_v1_type_level_fkey;
ALTER TABLE public.administrative_units_v2 RENAME CONSTRAINT administrative_units_v2_type_key_level_fkey TO administrative_units_v2_type_level_fkey;

ALTER TABLE public.province_details_v2 RENAME COLUMN reported_ward_count TO reported_child_count;
ALTER TABLE public.province_details_v2 RENAME CONSTRAINT province_details_v2_reported_ward_count_check TO province_details_v2_reported_child_count_check;
ALTER TABLE public.legal_documents_v2 RENAME COLUMN citation TO source_citation;
ALTER TABLE public.legal_documents_v2 RENAME CONSTRAINT legal_documents_v2_citation_check TO legal_documents_v2_source_citation_check;
ALTER TABLE public.legal_documents_v2 RENAME CONSTRAINT legal_documents_v2_citation_key TO legal_documents_v2_source_citation_key;
