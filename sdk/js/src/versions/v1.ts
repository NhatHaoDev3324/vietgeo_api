/** Logic riêng cho phiên bản V1 (tỉnh → huyện → xã). */

import type { ApiVersion } from '../types';
import type {
  AddressPathV1,
  DistrictBranchV1,
  ProvinceBranchV1,
} from '../types';

export const VERSION: ApiVersion = 'v1';

/** Đường dẫn endpoint cho V1. */
export const ENDPOINTS = {
  provinces: '/api/v1/',
  districts: (code: string) => `/api/v1/p/${encodeURIComponent(code)}`,
  wardPath: (code: string) => `/api/v1/w/${encodeURIComponent(code)}/path`,
  districtPath: (code: string) => `/api/v1/d/${encodeURIComponent(code)}/path`,
} as const;

/** Kiểu trả về của từng method V1. */
export type V1Types = {
  provinces: ProvinceBranchV1[];
  districts: DistrictBranchV1[];
  wardPath: AddressPathV1[];
  districtPath: AddressPathV1[];
};
