-- Resolve source and targets against the same snapshot. Display names are
-- localized in the preceding CTE, but full_name here is always the raw identity.
links AS MATERIALIZED (
    SELECT new_catalog AS catalog, new_code AS code
    FROM public.administrative_conversion_edges e JOIN input i ON i.catalog = 1 AND e.old_code = i.code
    UNION ALL
    SELECT old_catalog, old_code
    FROM public.administrative_conversion_edges e JOIN input i ON i.catalog = 2 AND e.new_code = i.code
), requested AS (
    SELECT catalog, code FROM input
    UNION ALL
    SELECT catalog, code FROM links
), addresses AS MATERIALIZED (
    SELECT u.catalog, u.level, u.code, u.full_name, p.code AS province_code,
           CASE WHEN u.catalog = 1 AND u.level = 2 THEN u.code ELSE d.code END AS district_code,
           jsonb_strip_nulls(jsonb_build_object(
               'province', p.unit,
               'district', CASE WHEN u.catalog = 1 AND u.level = 2 THEN u.unit ELSE d.unit END,
               'ward', CASE WHEN (u.catalog = 1 AND u.level = 3) OR (u.catalog = 2 AND u.level = 2) THEN u.unit END
           )) AS address
    FROM requested r
    JOIN display u ON u.catalog = r.catalog AND u.code = r.code
        AND u.level = CASE length(r.code) WHEN 2 THEN 1 WHEN 3 THEN 2 WHEN 5 THEN 4 - r.catalog END
    LEFT JOIN display d ON u.catalog = 1 AND u.level = 3 AND d.catalog = 1 AND d.level = 2 AND d.code = u.parent_code
    JOIN display p ON p.catalog = u.catalog AND p.level = 1
        AND p.code = CASE WHEN u.level = 1 THEN u.code ELSE COALESCE(d.parent_code, u.parent_code) END
), anchored AS MATERIALIZED (
    SELECT a.catalog, a.code, a.address, checked.has_gap
    FROM addresses a
    JOIN public.administrative_conversion_units checked
      ON checked.catalog = a.catalog AND checked.code = a.code AND checked.level = a.level
      AND checked.full_name = a.full_name AND checked.province_code = a.province_code
      AND checked.district_code IS NOT DISTINCT FROM a.district_code
), requested_district AS (
    SELECT u.parent_code FROM public.administrative_units_v1 u JOIN input i ON u.code = i.district
    WHERE u.level = 2
)
SELECT (EXISTS(SELECT FROM public.administrative_units_v1 WHERE level = 3)
        AND EXISTS(SELECT FROM public.administrative_units_v2 WHERE level = 2)) AS catalogs_loaded,
       EXISTS(SELECT FROM units WHERE catalog = i.catalog AND level = 1 AND code = i.province) AS province_exists,
       (i.district IS NULL OR EXISTS(SELECT FROM requested_district)) AS district_exists,
       (SELECT parent_code = i.province FROM requested_district) AS district_in_province,
       src.address AS source_address, src.province_code AS source_province, src.district_code AS source_district,
       ((known.code IS NOT NULL AND checked_src.code IS NULL)
        OR COALESCE(checked_src.has_gap, FALSE) OR COALESCE(targets.incomplete, FALSE)) AS incomplete,
       COALESCE(targets.addresses, '[]'::jsonb) AS targets
FROM input i
LEFT JOIN addresses src ON src.catalog = i.catalog AND src.code = i.code
LEFT JOIN public.administrative_conversion_units known ON known.catalog = i.catalog AND known.code = i.code
LEFT JOIN anchored checked_src ON checked_src.catalog = i.catalog AND checked_src.code = i.code
LEFT JOIN LATERAL (
    SELECT bool_or(dst.code IS NULL) AS incomplete,
           jsonb_agg(dst.address ORDER BY link.code COLLATE "C") FILTER (WHERE dst.code IS NOT NULL) AS addresses
    FROM links link
    LEFT JOIN anchored dst ON dst.catalog = link.catalog AND dst.code = link.code
    WHERE checked_src.code IS NOT NULL
) targets ON TRUE
