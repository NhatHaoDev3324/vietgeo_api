/**
 * VietGeo Public API - TypeScript types
 *
 * These types mirror the OpenAPI specification at openapi/vietgeo.openapi.yaml.
 * They are hand-maintained to match the backend contract. Do not drift.
 */

export type Locale = 'vn' | 'en';

/** Mã tỉnh 2 chữ số ASCII, giữ số 0 đầu. */
export type ProvinceCode = string;

/** Mã huyện 3 chữ số ASCII, giữ số 0 đầu. */
export type DistrictCode = string;

/** Mã cấp xã 5 chữ số ASCII, giữ số 0 đầu. */
export type WardCode = string;

/**
 * Trạng thái chuyển đổi địa chỉ.
 * - mapped: có quan hệ đối chiếu đầy đủ
 * - no_mapping: không có chứng cứ
 * - incomplete: có căn cứ nhưng một phần kết quả không thể xác minh
 */
export type ConversionStatus = 'mapped' | 'no_mapping' | 'incomplete';

/**
 * Trường cơ bản của một đơn vị hành chính.
 * `type` là nhãn đã bản địa hóa (ví dụ "Phường"), không phải khóa kỹ thuật ("ward").
 */
export interface UnitFields {
  code: string;
  name: string;
  full_name: string;
  type: string;
  slug: string;
}

export interface ProvinceUnit extends UnitFields {
  code: ProvinceCode;
}

export interface DistrictUnit extends UnitFields {
  code: DistrictCode;
}

export interface WardUnit extends UnitFields {
  code: WardCode;
}

/** Nhánh tỉnh v1: tỉnh → huyện → xã. */
export interface ProvinceBranchV1 extends ProvinceUnit {
  districts: DistrictBranchV1[];
}

/** Nhánh huyện v1: huyện → xã. */
export interface DistrictBranchV1 extends DistrictUnit {
  wards: WardUnit[];
}

/** Nhánh tỉnh v2: tỉnh → xã. */
export interface ProvinceBranchV2 extends ProvinceUnit {
  wards: WardUnit[];
}

/** Chuỗi tổ tiên cấp huyện v1: { province, district, ward? }. */
export interface AddressPathV1 {
  province: ProvinceUnit;
  district: DistrictUnit;
  ward?: WardUnit;
}

/** Chuỗi tổ tiên cấp huyện v1 (dùng cho district_path endpoint). */
export interface DistrictPathV1 {
  province: ProvinceUnit;
  district: DistrictUnit;
}

/** Chuỗi tổ tiên cấp xã v2: { province, ward }. */
export interface AddressPathV2 {
  province: ProvinceUnit;
  ward: WardUnit;
}

/** Địa chỉ đích trong kết quả chuyển đổi. */
export interface ConversionAddress {
  province: ProvinceUnit;
  district?: DistrictUnit;
  ward?: WardUnit;
}

/** Yêu cầu chuyển đổi v1 → v2. */
export interface OldAddressRequest {
  province_code: ProvinceCode;
  district_code?: DistrictCode | null;
  ward_code?: WardCode | null;
}

/** Yêu cầu chuyển đổi v2 → v1. */
export interface NewAddressRequest {
  province_code: ProvinceCode;
  ward_code: WardCode;
}

/** Phiên bản dữ liệu được hỗ trợ. */
export type ApiVersion = 'v1' | 'v2';

/** Cây tỉnh được bao bọc với phiên bản, tránh union type khó xử lý. */
export type ProvinceTree =
  | { version: 'v1'; data: ProvinceBranchV1[] }
  | { version: 'v2'; data: ProvinceBranchV2[] };

/** Kết quả lấy cấp con (huyện V1 / xã V2), bao bọc phiên bản. */
export type ChildrenResult =
  | { version: 'v1'; data: DistrictBranchV1[] }
  | { version: 'v2'; data: WardUnit[] };

/** Kết quả tìm kiếm địa giới (trả về từ geo.search). */
export interface UnitMatch {
  /** Mã đơn vị hành chính (giữ số 0 đầu). */
  code: string;
  /** Tên đơn vị hành chính. */
  name: string;
  /** Tên đầy đủ. */
  full_name: string;
  /** Loại đơn vị (ví dụ "Phường", "Quận", "Tỉnh"). */
  type: string;
  /** Slug của đơn vị. */
  slug: string;
  /** Cấp hành chính: "province", "district", "ward". */
  level: 'province' | 'district' | 'ward';
  /** Phiên bản dữ liệu: "v1" hoặc "v2". */
  version: 'v1' | 'v2';
}

/** Tùy chọn chuyển đổi địa chỉ V1↔V2. */
export interface ConversionOptions {
  /** Phiên bản nguồn: "v1" hoặc "v2". */
  from: 'v1' | 'v2';
  /** Phiên bản đích: "v1" hoặc "v2". */
  to: 'v1' | 'v2';
}

/**
 * Envelope lỗi chuẩn của VietGeo API.
 * Tất cả phản hồi lỗi đều tuân theo hình thức này.
 */
export interface ErrorEnvelope {
  success: false;
  code: string;
  message: string;
  errors?: Record<string, string[]>;
}

/** Lỗi validation chi tiết. */
export interface ValidationError extends ErrorEnvelope {
  code: 'VALIDATION_ERROR';
  message: 'Invalid input data';
  errors: Record<string, string[]>;
}

/** Thành công envelope (dùng cho /, /health, /ready). */
export interface SuccessEnvelope<T> {
  success: true;
  code: 'SUCCESS';
  message: 'Request succeeded';
  data: T;
}

/** Response của /health. */
export interface HealthResponse {
  status: 'ok';
  version: string;
}

/** Response của /ready. */
export interface ReadyResponse {
  status: 'ready';
  version: string;
}

/** Response của /. */
export interface HomeResponse {
  data: 'VietGeo Api';
}

/** Cấu hình tạo VietGeo. */
export interface VietGeoConfig {
  /** Phiên bản API: "v1" hoặc "v2". Mặc định "v1". */
  version?: ApiVersion;
  /** Base URL của API. Mặc định là production server. */
  baseURL?: string;
  /** Thời gian chờ request tính bằng milliseconds. Mặc định 10_000. */
  timeoutMs?: number;
  /** Ngôn ngữ phản hồi: "vn" hoặc "en". Mặc định "vn". */
  local?: 'vn' | 'en';
  /** Bật/tắt cache trong bộ nhớ. Mặc định true. */
  cache?: boolean;
  /** Thời gian cache tính bằng giây. 0 = không hết hạn. Mặc định 0. */
  cacheTTLSeconds?: number;
  /** Header tùy chọn (hiện API không yêu cầu auth). */
  headers?: Record<string, string>;
}

/**
 * Các lỗi có thể ném bởi SDK.
 */
export interface VietGeoErrorOptions {
  status: number;
  code: string;
  message: string;
  errors?: Record<string, string[]>;
  body?: unknown;
  url: string;
}
