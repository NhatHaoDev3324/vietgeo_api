/** Chuẩn hóa yêu cầu chuyển đổi địa chỉ giữa V1 và V2. */

import type { NewAddressRequest, OldAddressRequest } from "./types";

/** Xây dựng body cho endpoint /api/cv/old-to-new (V1 → V2). */
export function buildOldToNew(body: OldAddressRequest): OldAddressRequest {
  return {
    province_code: body.province_code,
    district_code: body.district_code,
    ward_code: body.ward_code,
  };
}

/** Xây dựng body cho endpoint /api/cv/new-to-old (V2 → V1). */
export function buildNewToOld(body: NewAddressRequest): NewAddressRequest {
  return {
    province_code: body.province_code,
    ward_code: body.ward_code,
  };
}
