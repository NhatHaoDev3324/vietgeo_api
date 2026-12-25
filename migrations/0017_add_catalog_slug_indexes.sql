CREATE INDEX administrative_units_v1_slug_idx ON public.administrative_units_v1 (slug);
CREATE INDEX administrative_units_v2_slug_en_idx ON public.administrative_units_v2 (public.administrative_unit_slug(name_en));
