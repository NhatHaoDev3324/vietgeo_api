/** Chuẩn hóa yêu cầu chuyển đổi địa chỉ giữa V1 và V2. */

import type {
  ConversionOptions,
  NewAddressRequest,
  OldAddressRequest,
} from './types';

/** Xây dựng body cho endpoint /api/cv/old-to-new (V1 → V2). */
export function buildOldToNew(
  body: OldAddressRequest,
  _options: ConversionOptions,
): OldAddressRequest {
  return {
    province_code: body.province_code,
    district_code: body.district_code ?? null,
    ward_code: body.ward_code ?? null,
  };
}

/** Xây dựng body cho endpoint /api/cv/new-to-old (V2 → V1). */
export function buildNewToOld(
  body: NewAddressRequest,
  _options: ConversionOptions,
): NewAddressRequest {
  return {
    province_code: body.province_code,
    ward_code: body.ward_code,
  };
}

/** Chuẩn hóa tùy chọn chuyển đổi, ném lỗi nếu from/to không hợp lệ hoặc bằng nhau. */
export function resolveConversionOptions(
  options: ConversionOptions,
): { from: 'v1' | 'v2'; to: 'v1' | 'v2' } {
  if (options.from === options.to) {
    throw new Error(
      `Cannot convert from ${options.from} to ${options.to}: versions must differ`,
    );
  }
  return options;
}
