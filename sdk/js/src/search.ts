/** Tìm kiếm địa giới phía client trên dữ liệu đã cache. */

import type { UnitMatch } from "./types";
import type {
  DistrictBranchV1,
  ProvinceBranchV1,
  ProvinceBranchV2,
  WardUnit,
} from "./types";

type UnitNode = {
  code: string;
  name: string;
  full_name: string;
  type: string;
  slug: string;
  level: "province" | "district" | "ward";
  version: "v1" | "v2";
  children?: UnitNode[];
};

/** Chuẩn hóa đơn vị từ các kiểu phản hồi backend thành UnitNode. */
function normalizeUnit(
  unit: ProvinceBranchV1 | DistrictBranchV1 | WardUnit,
  level: "province" | "district" | "ward",
  version: "v1" | "v2",
): UnitNode {
  return {
    code: unit.code,
    name: unit.name,
    full_name: unit.full_name,
    type: unit.type,
    slug: unit.slug,
    level,
    version,
    children:
      "districts" in unit && unit.districts
        ? (unit.districts as DistrictBranchV1[]).map((d) =>
            normalizeUnit(d, "district", version),
          )
        : "wards" in unit && unit.wards
          ? (unit.wards as WardUnit[]).map((w) =>
              normalizeUnit(w, "ward", version),
            )
          : undefined,
  };
}

/** Trích xuất tất cả đơn vị từ cây dữ liệu thành danh sách phẳng. */
function flattenUnits(
  data: ProvinceBranchV1[] | ProvinceBranchV2[],
  version: "v1" | "v2",
): UnitNode[] {
  const result: UnitNode[] = [];

  for (const province of data) {
    const p = normalizeUnit(province, "province", version);
    result.push(p);

    if (version === "v1") {
      const v1Province = province as ProvinceBranchV1;
      if (v1Province.districts) {
        for (const district of v1Province.districts) {
          result.push(normalizeUnit(district, "district", version));
          if (district.wards) {
            for (const ward of district.wards) {
              result.push(normalizeUnit(ward, "ward", version));
            }
          }
        }
      }
    } else {
      const v2Province = province as ProvinceBranchV2;
      if (v2Province.wards) {
        for (const ward of v2Province.wards) {
          result.push(normalizeUnit(ward, "ward", version));
        }
      }
    }
  }

  return result;
}

/** Kiểm tra chuỗi có khớp từ khóa (không phân biệt hoa thường, bỏ dấu đơn giản). */
function matches(text: string, keyword: string): boolean {
  const normalize = (s: string) =>
    s
      .toLowerCase()
      .replace(/à|á|ạ|ả|ã|â|ầ|ấ|ậ|ẩ|ẫ|ă|ằ|ắ|ặ|ẳ|ẵ/g, "a")
      .replace(/è|é|ẹ|ẻ|ẽ|ê|ề|ế|ệ|ể|ễ/g, "e")
      .replace(/ì|í|ị|ỉ|ĩ/g, "i")
      .replace(/ò|ó|ọ|ỏ|õ|ô|ồ|ố|ộ|ổ|ỗ|ơ|ờ|ớ|ợ|ở|ỡ/g, "o")
      .replace(/ù|ú|ụ|ủ|ũ|ư|ừ|ứ|ự|ử|ữ/g, "u")
      .replace(/ỳ|ý|ỵ|ỷ|ỹ/g, "y")
      .replace(/đ/g, "d");

  const nText = normalize(text);
  const nKeyword = normalize(keyword);

  return nText.includes(nKeyword);
}

/**
 * Tìm kiếm địa giới theo mã, tên, hoặc slug.
 * Dữ liệu đầu vào là cây đã fetch qua `provinces()`.
 */
export function searchUnits(
  data: ProvinceBranchV1[] | ProvinceBranchV2[],
  keyword: string,
  version: "v1" | "v2",
): UnitMatch[] {
  if (!keyword || keyword.trim().length === 0) return [];

  const units = flattenUnits(data, version);
  const kw = keyword.trim();

  const results: UnitMatch[] = [];

  for (const unit of units) {
    const codeMatch = unit.code === kw;
    const nameMatch = matches(unit.name, kw);
    const fullNameMatch = matches(unit.full_name, kw);
    const slugMatch = matches(unit.slug, kw);

    if (codeMatch || nameMatch || fullNameMatch || slugMatch) {
      results.push({
        code: unit.code,
        name: unit.name,
        full_name: unit.full_name,
        type: unit.type,
        slug: unit.slug,
        level: unit.level,
        version,
      });
    }
  }

  // Sắp xếp: mã chính xác trước, sau đó tên, full_name, slug
  results.sort((a, b) => {
    const aExact = a.code === kw ? 0 : 1;
    const bExact = b.code === kw ? 0 : 1;
    if (aExact !== bExact) return aExact - bExact;
    return a.name.localeCompare(b.name, "vi");
  });

  return results;
}

/**
 * Lấy đơn vị theo mã duy nhất.
 * Trả về null nếu không tìm thấy.
 */
export function getUnitByCode(
  data: ProvinceBranchV1[] | ProvinceBranchV2[],
  code: string,
  version: "v1" | "v2",
): UnitMatch | null {
  const units = flattenUnits(data, version);
  const found = units.find((u) => u.code === code);

  if (!found) return null;

  return {
    code: found.code,
    name: found.name,
    full_name: found.full_name,
    type: found.type,
    slug: found.slug,
    level: found.level,
    version,
  };
}
