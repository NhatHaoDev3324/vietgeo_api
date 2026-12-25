/** Logic riêng cho phiên bản V2 (tỉnh → xã). */

import type { ApiVersion } from '../types';
import type {
  AddressPathV2,
  ProvinceBranchV2,
  WardUnit,
} from '../types';

export const VERSION: ApiVersion = 'v2';

/** Đường dẫn endpoint cho V2. */
export const ENDPOINTS = {
  provinces: '/api/v2/',
  wards: (code: string) => `/api/v2/p/${encodeURIComponent(code)}`,
  wardPath: (code: string) => `/api/v2/w/${encodeURIComponent(code)}/path`,
} as const;

/** Kiểu trả về của từng method V2. */
export type V2Types = {
  provinces: ProvinceBranchV2[];
  wards: WardUnit[];
  wardPath: AddressPathV2[];
};
