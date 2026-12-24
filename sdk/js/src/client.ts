/**
 * VietGeo Public API - HTTP client
 *
 * Thin Fetch-based client with timeout, unified error handling, and typed
 * responses. No business logic lives here; it only talks to the API.
 */

import type {
  AddressPathV1,
  AddressPathV2,
  ConversionAddress,
  HealthResponse,
  HomeResponse,
  NewAddressRequest,
  OldAddressRequest,
  ProvinceBranchV1,
  ProvinceBranchV2,
  ReadyResponse,
  VietGeoErrorOptions,
} from './types';
import {
  createVietGeoError,
  VietGeoError,
  VietGeoNetworkError,
  VietGeoNotFoundError,
  VietGeoValidationError,
} from './errors';

const DEFAULT_BASE_URL = 'https://api.vietgeo.vn';
const DEFAULT_TIMEOUT_MS = 10_000;

/** Cấu hình tạo client. */
export interface VietGeoClientOptions {
  /** Base URL của API. Mặc định là production server. */
  baseURL?: string;
  /** Thời gian chờ request tính bằng milliseconds. Mặc định 10_000. */
  timeoutMs?: number;
  /** Header Authorization tùy chọn (hiện API không yêu cầu auth). */
  headers?: Record<string, string>;
}

/** Base class cho các client gọi API, xử lý fetch + parse lỗi. */
abstract class BaseClient {
  protected readonly baseURL: string;
  protected readonly timeoutMs: number;
  protected readonly headers: Record<string, string>;

  protected constructor(options: VietGeoClientOptions = {}) {
    this.baseURL = options.baseURL?.replace(/\/+$/, '') ?? DEFAULT_BASE_URL;
    this.timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS;
    this.headers = options.headers ?? {};
  }

  protected async get<T>(path: string, local?: 'vn' | 'en'): Promise<T> {
    const url = new URL(`${this.baseURL}${path}`);
    if (local) url.searchParams.set('local', local);
    let res: Response;
    try {
      res = await fetch(url.toString(), {
        signal: AbortSignal.timeout(this.timeoutMs),
        headers: this.headers,
      });
    } catch {
      throw new VietGeoNetworkError('Network request failed', undefined, url.toString());
    }
    return this.parse<T>(res, url.toString());
  }

  protected async post<T, B>(path: string, body: B, local?: 'vn' | 'en'): Promise<T[]> {
    const url = new URL(`${this.baseURL}${path}`);
    if (local) url.searchParams.set('local', local);
    let res: Response;
    try {
      res = await fetch(url.toString(), {
        method: 'POST',
        signal: AbortSignal.timeout(this.timeoutMs),
        headers: { 'Content-Type': 'application/json', ...this.headers },
        body: JSON.stringify(body),
      });
    } catch {
      throw new VietGeoNetworkError('Network request failed', undefined, url.toString());
    }
    return this.parse<T[]>(res, url.toString());
  }

  protected async parse<T>(res: Response, url: string): Promise<T> {
    const text = await res.text();
    if (!res.ok) {
      let body: unknown = {};
      try {
        body = JSON.parse(text);
      } catch {
        // ignore
      }
      throw createVietGeoError({
        status: res.status,
        ...(body as Record<string, unknown>),
        url,
      });
    }
    return JSON.parse(text) as T;
  }
}

/**
 * Client gọi API phiên bản v1 (3 cấp: tỉnh → huyện → xã).
 *
 * @example
 * import { VietGeoV1 } from 'vietgeo';
 *
 * const v1 = new VietGeoV1();
 * const tree = await v1.tree();
 * const districts = await v1.children('01');
 */
export class VietGeoV1 extends BaseClient {
  /** GET /api/v1/ — Toàn bộ cây v1 (tỉnh → huyện → xã). */
  async tree(local?: 'vn' | 'en'): Promise<ProvinceBranchV1[]> {
    return this.get<ProvinceBranchV1[]>('/api/v1/', local);
  }

  /** GET /api/v1/p/{code} — Huyện thuộc tỉnh (mã hoặc slug). */
  async children(code: string, local?: 'vn' | 'en'): Promise<DistrictBranchV1[]> {
    return this.get<DistrictBranchV1[]>(`/api/v1/p/${encodeURIComponent(code)}`, local);
  }

  /** GET /api/v1/d/{code}/path — Chuỗi tổ tiên cấp huyện. */
  async districtPath(code: string, local?: 'vn' | 'en'): Promise<AddressPathV1[]> {
    return this.get<AddressPathV1[]>(`/api/v1/d/${encodeURIComponent(code)}/path`, local);
  }

  /** GET /api/v1/w/{code}/path — Chuỗi tổ tiên cấp xã. */
  async wardPath(code: string, local?: 'vn' | 'en'): Promise<AddressPathV1[]> {
    return this.get<AddressPathV1[]>(`/api/v1/w/${encodeURIComponent(code)}/path`, local);
  }

  /** GET /api/v1/ — Toàn bộ tỉnh (alias của tree). */
  async getProvince(local?: 'vn' | 'en'): Promise<ProvinceBranchV1[]> {
    return this.tree(local);
  }

  /** GET /api/v1/p/{code} — Huyện thuộc tỉnh (alias của children). */
  async getDistrict(code: string, local?: 'vn' | 'en'): Promise<DistrictBranchV1[]> {
    return this.children(code, local);
  }

  /** GET /api/v1/w/{code}/path — Chuỗi tổ tiên cấp xã (alias của wardPath). */
  async getWard(code: string, local?: 'vn' | 'en'): Promise<AddressPathV1[]> {
    return this.wardPath(code, local);
  }

  /** GET /api/v1/d/{code}/path — Chuỗi tổ tiên cấp huyện (alias của districtPath). */
  async getDistrictPath(code: string, local?: 'vn' | 'en'): Promise<AddressPathV1[]> {
    return this.districtPath(code, local);
  }

  /** GET /api/v1/w/{code}/path — Chuỗi tổ tiên cấp xã (alias của wardPath). */
  async getWardPath(code: string, local?: 'vn' | 'en'): Promise<AddressPathV1[]> {
    return this.wardPath(code, local);
  }
}

/**
 * Client gọi API phiên bản v2 (2 cấp: tỉnh → xã).
 *
 * @example
 * import { VietGeoV2 } from 'vietgeo';
 *
 * const v2 = new VietGeoV2();
 * const tree = await v2.tree('en');
 * const wards = await v2.children('01');
 */
export class VietGeoV2 extends BaseClient {
  /** GET /api/v2/ — Toàn bộ cây v2 (tỉnh → xã). */
  async tree(local?: 'vn' | 'en'): Promise<ProvinceBranchV2[]> {
    return this.get<ProvinceBranchV2[]>('/api/v2/', local);
  }

  /** GET /api/v2/p/{code} — Xã thuộc tỉnh (mã hoặc slug). */
  async children(code: string, local?: 'vn' | 'en'): Promise<WardUnit[]> {
    return this.get<WardUnit[]>(`/api/v2/p/${encodeURIComponent(code)}`, local);
  }

  /** GET /api/v2/w/{code}/path — Chuỗi tổ tiên cấp xã. */
  async wardPath(code: string, local?: 'vn' | 'en'): Promise<AddressPathV2[]> {
    return this.get<AddressPathV2[]>(`/api/v2/w/${encodeURIComponent(code)}/path`, local);
  }

  /** GET /api/v2/ — Toàn bộ tỉnh (alias của tree). */
  async getProvince(local?: 'vn' | 'en'): Promise<ProvinceBranchV2[]> {
    return this.tree(local);
  }

  /** GET /api/v2/p/{code} — Xã thuộc tỉnh (alias của children). */
  async getWard(code: string, local?: 'vn' | 'en'): Promise<WardUnit[]> {
    return this.children(code, local);
  }

  /** GET /api/v2/w/{code}/path — Chuỗi tổ tiên cấp xã (alias của wardPath). */
  async getWardPath(code: string, local?: 'vn' | 'en'): Promise<AddressPathV2[]> {
    return this.wardPath(code, local);
  }
}

/**
 * Client tổng hợp gọi VietGeo Public API.
 *
 * Chứa các endpoint chung (/, /health, /ready) và chuyển đổi địa chỉ.
 * Có hai thuộc tính `v1` và `v2` để gọi API theo phiên bản.
 *
 * @example
 * import { VietGeoClient } from 'vietgeo';
 *
 * const client = new VietGeoClient();
 * await client.home();
 * const v1 = new VietGeoV1(client['options']); // hoặc tạo riêng
 */
export class VietGeoClient extends BaseClient {
  /** Client phiên bản v1 (3 cấp: tỉnh → huyện → xã). */
  readonly v1: VietGeoV1;
  /** Client phiên bản v2 (2 cấp: tỉnh → xã). */
  readonly v2: VietGeoV2;

  constructor(options: VietGeoClientOptions = {}) {
    super(options);
    this.v1 = new VietGeoV1(options);
    this.v2 = new VietGeoV2(options);
  }

  /** GET / — Trang chủ. */
  async home(): Promise<HomeResponse> {
    return this.get<HomeResponse>('/');
  }

  /** GET /health — Liveness check. */
  async health(): Promise<HealthResponse> {
    return this.get<HealthResponse>('/health');
  }

  /** GET /ready — Readiness check. */
  async ready(): Promise<ReadyResponse> {
    return this.get<ReadyResponse>('/ready');
  }

  /** POST /api/cv/old-to-new — Chuyển địa chỉ v1 → v2. */
  async convertOldToNew(body: OldAddressRequest, local?: 'vn' | 'en'): Promise<ConversionAddress[]> {
    return this.post<ConversionAddress[], OldAddressRequest>('/api/cv/old-to-new', body, local);
  }

  /** POST /api/cv/new-to-old — Chuyển địa chỉ v2 → v1. */
  async convertNewToOld(body: NewAddressRequest, local?: 'vn' | 'en'): Promise<ConversionAddress[]> {
    return this.post<ConversionAddress[], NewAddressRequest>('/api/cv/new-to-old', body, local);
  }
}

export {
  VietGeoError,
  VietGeoValidationError,
  VietGeoNotFoundError,
  VietGeoNetworkError,
};
export type { VietGeoErrorOptions };
