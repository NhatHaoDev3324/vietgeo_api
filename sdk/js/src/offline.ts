import { conversionsJson, v1Json, v2Json } from "./data.js";
import { invalid, notFound } from "./errors.js";
import type {
  AddressPathV1,
  AddressPathV2,
  ConversionAddress,
  ConversionResult,
  ConversionStatus,
  DistrictPathV1,
  DistrictUnit,
  Locale,
  NewAddressRequest,
  OldAddressRequest,
  ProvinceUnit,
  ProvinceV1,
  ProvinceV2,
  UnitFields,
  WardUnit,
} from "./types.js";

interface Row extends UnitFields {
  parent_code: string | null;
  name_en: string;
  full_name_en: string;
  type_en: string;
  slug_en: string;
}

interface Catalog {
  rows: Row[];
  byCode: Map<string, Row>;
  children: Map<string | null, Row[]>;
  slugParents: Record<Locale, Map<number, Map<string, Row[]>>>;
}

function catalog(json: string): Catalog {
  const rows: Row[] = JSON.parse(json);
  const byCode = new Map<string, Row>();
  const children = new Map<string | null, Row[]>();
  const slugParents: Catalog["slugParents"] = { vn: new Map(), en: new Map() };
  for (const row of rows) {
    byCode.set(row.code, row);
    const siblings = children.get(row.parent_code);
    if (siblings) siblings.push(row);
    else children.set(row.parent_code, [row]);
    if (row.code.length === 2 || row.code.length === 3) {
      for (const [locale, slug] of [
        ["vn", row.slug],
        ["en", row.slug_en],
      ] as const) {
        let byWidth = slugParents[locale].get(row.code.length);
        if (!byWidth)
          slugParents[locale].set(row.code.length, (byWidth = new Map()));
        const parents = byWidth.get(slug);
        if (parents) parents.push(row);
        else byWidth.set(slug, [row]);
      }
    }
  }
  return { rows, byCode, children, slugParents };
}

type Mapping = { status: ConversionStatus; targets: string[] };
const old = catalog(v1Json);
const current = catalog(v2Json);
const [forward, reverse]: [Record<string, Mapping>, Record<string, Mapping>] =
  JSON.parse(conversionsJson);

function validateLocale(locale: Locale): void {
  if (locale !== "vn" && locale !== "en")
    invalid("local", "Chỉ chấp nhận vn hoặc en");
}

function unit(row: Row, locale: Locale): UnitFields {
  return locale === "en"
    ? {
        code: row.code,
        name: row.name_en,
        full_name: row.full_name_en,
        type: row.type_en,
        slug: row.slug_en,
      }
    : {
        code: row.code,
        name: row.name,
        full_name: row.full_name,
        type: row.type,
        slug: row.slug,
      };
}

function validateCode(
  code: unknown,
  width: number,
  field = "code",
): asserts code is string {
  if (
    typeof code !== "string" ||
    code.length !== width ||
    /[^0-9]/.test(code)
  ) {
    invalid(field, `Dùng mã gồm ${width} chữ số ASCII`);
  }
}

function lookup(data: Catalog, code: string): Row {
  return data.byCode.get(code) ?? notFound(code);
}

function descendants(data: Catalog, parent: string | null): Row[] {
  return data.children.get(parent) ?? [];
}

function list(
  data: Catalog,
  parent: string,
  width: number,
  locale: Locale,
): UnitFields[] {
  validateLocale(locale);
  if (typeof parent !== "string") invalid("code", "Dùng mã hoặc slug hợp lệ");
  const numeric = !/[^0-9]/.test(parent);
  if (numeric && parent.length === width) {
    const row = data.byCode.get(parent);
    if (row)
      return descendants(data, row.code).map((child) => unit(child, locale));
  }
  if (parent.length > 120 || /[^a-z0-9-]|^-|-$|--/.test(parent)) {
    invalid("code", "Dùng mã hoặc slug hợp lệ");
  }
  const parents = data.slugParents[locale].get(width)?.get(parent) ?? [];
  if (parents.length === 0) {
    if (numeric) validateCode(parent, width);
    notFound(parent);
  }
  const rows = parents.flatMap((row) => descendants(data, row.code));
  if (parents.length > 1) rows.sort((a, b) => (a.code < b.code ? -1 : 1));
  return rows.map((row) => unit(row, locale));
}

function provinces(data: Catalog, locale: Locale): ProvinceUnit[] {
  validateLocale(locale);
  return descendants(data, null).map((row) => unit(row, locale));
}

function parentOf(data: Catalog, row: Row): Row {
  return data.byCode.get(row.parent_code!)!;
}

function districtPath(row: Row, locale: Locale): DistrictPathV1 {
  return {
    province: unit(parentOf(old, row), locale),
    district: unit(row, locale),
  };
}

function oldWardPath(row: Row, locale: Locale): AddressPathV1 {
  return {
    ...districtPath(parentOf(old, row), locale),
    ward: unit(row, locale),
  };
}

function currentWardPath(row: Row, locale: Locale): AddressPathV2 {
  return {
    province: unit(parentOf(current, row), locale),
    ward: unit(row, locale),
  };
}

function address(
  data: Catalog,
  code: string,
  locale: Locale,
): ConversionAddress {
  const row = data.byCode.get(code)!;
  if (row.parent_code === null) return { province: unit(row, locale) };
  if (data === current) return currentWardPath(row, locale);
  return row.code.length === 3
    ? districtPath(row, locale)
    : oldWardPath(row, locale);
}

function convert(
  data: Catalog,
  mapping: Record<string, Mapping>,
  body: OldAddressRequest | NewAddressRequest,
  locale: Locale,
): ConversionResult {
  validateLocale(locale);
  if (!body || typeof body !== "object" || Array.isArray(body)) {
    invalid("body", "Địa chỉ phải là một đối tượng");
  }
  const province = body.province_code;
  const district =
    data === old && body && "district_code" in body
      ? (body.district_code ?? undefined)
      : undefined;
  const ward = body?.ward_code ?? undefined;
  validateCode(province, 2, "province_code");
  if (district !== undefined) validateCode(district, 3, "district_code");
  if (data === current || ward !== undefined)
    validateCode(ward, 5, "ward_code");

  lookup(data, province);
  const districtRow =
    district === undefined ? undefined : lookup(data, district);
  const wardRow = ward === undefined ? undefined : lookup(data, ward);
  if (districtRow && districtRow.parent_code !== province) {
    invalid("district_code", "Huyện không thuộc tỉnh đã chọn");
  }
  if (wardRow) {
    const parent = parentOf(data, wardRow);
    if ((data === old ? parent.parent_code : parent.code) !== province) {
      invalid("ward_code", "Đơn vị cấp xã không thuộc tỉnh đã chọn");
    }
    if (district !== undefined && parent.code !== district) {
      invalid("ward_code", "Đơn vị cấp xã không thuộc huyện đã chọn");
    }
  }

  const match = mapping[ward ?? district ?? province];
  if (!match) return { status: "no_mapping", targets: [] };
  const target = data === old ? current : old;
  return {
    status: match.status,
    targets: match.targets.map((code) => address(target, code, locale)),
  };
}

/** Danh mục ba cấp trước ngày 01/07/2025. */
export const VietGeoV1 = {
  tree(locale: Locale = "vn"): ProvinceV1[] {
    return provinces(old, locale).map((province) => ({
      ...province,
      districts: descendants(old, province.code).map((district) => ({
        ...unit(district, locale),
        wards: descendants(old, district.code).map((ward) =>
          unit(ward, locale),
        ),
      })),
    }));
  },
  getProvince(locale: Locale = "vn"): ProvinceUnit[] {
    return provinces(old, locale);
  },
  getDistrict(province: string, locale: Locale = "vn"): DistrictUnit[] {
    return list(old, province, 2, locale);
  },
  getWard(district: string, locale: Locale = "vn"): WardUnit[] {
    return list(old, district, 3, locale);
  },
  getDistrictPath(code: string, locale: Locale = "vn"): DistrictPathV1 {
    validateLocale(locale);
    validateCode(code, 3);
    return districtPath(lookup(old, code), locale);
  },
  getWardPath(code: string, locale: Locale = "vn"): AddressPathV1 {
    validateLocale(locale);
    validateCode(code, 5);
    return oldWardPath(lookup(old, code), locale);
  },
  convertV1ToV2(
    body: OldAddressRequest,
    locale: Locale = "vn",
  ): ConversionResult {
    return convert(old, forward, body, locale);
  },
};

/** Danh mục hai cấp từ ngày 01/07/2025. */
export const VietGeoV2 = {
  tree(locale: Locale = "vn"): ProvinceV2[] {
    return provinces(current, locale).map((province) => ({
      ...province,
      wards: descendants(current, province.code).map((ward) =>
        unit(ward, locale),
      ),
    }));
  },
  getProvince(locale: Locale = "vn"): ProvinceUnit[] {
    return provinces(current, locale);
  },
  getWard(province: string, locale: Locale = "vn"): WardUnit[] {
    return list(current, province, 2, locale);
  },
  getWardPath(code: string, locale: Locale = "vn"): AddressPathV2 {
    validateLocale(locale);
    validateCode(code, 5);
    return currentWardPath(lookup(current, code), locale);
  },
  convertV2ToV1(
    body: NewAddressRequest,
    locale: Locale = "vn",
  ): ConversionResult {
    return convert(current, reverse, body, locale);
  },
};
