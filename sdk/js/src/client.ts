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

/** Client chung cho các endpoint service (/, /health, /ready). */
class ServiceClient {
  constructor(private readonly baseURL: string, private readonly timeoutMs: number, private readonly headers: Record<string, string>) {}

  async home(): Promise<HomeResponse> {
    return this.get<HomeResponse>('/');
  }

  async health(): Promise<HealthResponse> {
    return this.get<HealthResponse>('/health');
  }

  async ready(): Promise<ReadyResponse> {
    return this.get<ReadyResponse>('/ready');
  }

  private async get<T>(path: string): Promise<T> {
    let res: Response;
    try {
      res = await fetch(`${this.baseURL}${path}`, {
        signal: AbortSignal.timeout(this.timeoutMs),
        headers: this.headers,
      });
    } catch {
      throw new VietGeoNetworkError('Network request failed', undefined, `${this.baseURL}${path}`);
    }
    return this.parse<T>(res, `${this.baseURL}${path}`);
  }

  private async parse<T>(res: Response, url: string): Promise<T> {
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

/** Client cho namespace v1 (GET /api/v1/...). */
export class VietGeoV1Client {
  constructor(private readonly baseURL: string, private readonly timeoutMs: number, private readonly headers: Record<string, string>) {}

  /** GET /api/v1/ — Toàn bộ cây v1 (tỉnh → huyện → xã). */
  async tree(local?: 'vn' | 'en'): Promise<ProvinceBranchV1[]> {
    const url = new URL(`${this.baseURL}/api/v1/`);
    if (local) url.searchParams.set('local', local);
    return this.get<ProvinceBranchV1[]>(url.toString());
  }

  /** GET /api/v1/p/{code} — Huyện thuộc tỉnh (mã hoặc slug). */
  async children(code: string, local?: 'vn' | 'en'): Promise<DistrictBranchV1[]> {
    const url = new URL(`${this.baseURL}/api/v1/p/${encodeURIComponent(code)}`);
    if (local) url.searchParams.set('local', local);
    return this.get<DistrictBranchV1[]>(url.toString());
  }

  /** GET /api/v1/d/{code}/path — Chuỗi tổ tiên cấp huyện. */
  async districtPath(code: string, local?: 'vn' | 'en'): Promise<AddressPathV1[]> {
    const url = new URL(`${this.baseURL}/api/v1/d/${encodeURIComponent(code)}/path`);
    if (local) url.searchParams.set('local', local);
    return this.get<AddressPathV1[]>(url.toString());
  }

  /** GET /api/v1/w/{code}/path — Chuỗi tổ tiên cấp xã. */
  async wardPath(code: string, local?: 'vn' | 'en'): Promise<AddressPathV1[]> {
    const url = new URL(`${this.baseURL}/api/v1/w/${encodeURIComponent(code)}/path`);
    if (local) url.searchParams.set('local', local);
    return this.get<AddressPathV1[]>(url.toString());
  }

  private async get<T>(url: string): Promise<T> {
    let res: Response;
    try {
      res = await fetch(url, { signal: AbortSignal.timeout(this.timeoutMs), headers: this.headers });
    } catch {
      throw new VietGeoNetworkError('Network request failed', undefined, url);
    }
    return this.parse<T>(res, url);
  }

  private async parse<T>(res: Response, url: string): Promise<T> {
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

/** Client cho namespace v2 (GET /api/v2/...). */
export class VietGeoV2Client {
  constructor(private readonly baseURL: string, private readonly timeoutMs: number, private readonly headers: Record<string, string>) {}

  /** GET /api/v2/ — Toàn bộ cây v2 (tỉnh → xã). */
  async tree(local?: 'vn' | 'en'): Promise<ProvinceBranchV2[]> {
    const url = new URL(`${this.baseURL}/api/v2/`);
    if (local) url.searchParams.set('local', local);
    return this.get<ProvinceBranchV2[]>(url.toString());
  }

  /** GET /api/v2/p/{code} — Xã thuộc tỉnh (mã hoặc slug). */
  async children(code: string, local?: 'vn' | 'en'): Promise<WardUnit[]> {
    const url = new URL(`${this.baseURL}/api/v2/p/${encodeURIComponent(code)}`);
    if (local) url.searchParams.set('local', local);
    return this.get<WardUnit[]>(url.toString());
  }

  /** GET /api/v2/w/{code}/path — Chuỗi tổ tiên cấp xã. */
  async wardPath(code: string, local?: 'vn' | 'en'): Promise<AddressPathV2[]> {
    const url = new URL(`${this.baseURL}/api/v2/w/${encodeURIComponent(code)}/path`);
    if (local) url.searchParams.set('local', local);
    return this.get<AddressPathV2[]>(url.toString());
  }

  private async get<T>(url: string): Promise<T> {
    let res: Response;
    try {
      res = await fetch(url, { signal: AbortSignal.timeout(this.timeoutMs), headers: this.headers });
    } catch {
      throw new VietGeoNetworkError('Network request failed', undefined, url);
    }
    return this.parse<T>(res, url);
  }

  private async parse<T>(res: Response, url: string): Promise<T> {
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
 * Client gọi VietGeo Public API.
 *
 * Sử dụng Fetch API gốc, không phụ thuộc HTTP client nặng. Tất cả lỗi HTTP
 * được chuyển thành VietGeoError hoặc subclasses tương ứng.
 *
 * Có hai namespace:
 * - `client.v1` — API phiên bản v1 (3 cấp: tỉnh → huyện → xã)
 * - `client.v2` — API phiên bản v2 (2 cấp: tỉnh → xã)
 *
 * @example
 * import { VietGeoClient } from 'vietgeo';
 *
 * const client = new VietGeoClient();
 * const v1 = await client.v1.tree();
 * const v2 = await client.v2.tree();
 */
export class VietGeoClient {
  readonly v1: VietGeoV1Client;
  readonly v2: VietGeoV2Client;

  private readonly service: ServiceClient;

  constructor(options: VietGeoClientOptions = {}) {
    this.baseURL = options.baseURL?.replace(/\/+$/, '') ?? DEFAULT_BASE_URL;
    this.timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS;
    this.headers = options.headers ?? {};

    this.service = new ServiceClient(this.baseURL, this.timeoutMs, this.headers);
    this.v1 = new VietGeoV1Client(this.baseURL, this.timeoutMs, this.headers);
    this.v2 = new VietGeoV2Client(this.baseURL, this.timeoutMs, this.headers);
  }

  /** GET / — Trang chủ. */
  async home(): Promise<HomeResponse> {
    return this.service.home();
  }

  /** GET /health — Liveness check. */
  async health(): Promise<HealthResponse> {
    return this.service.health();
  }

  /** GET /ready — Readiness check. */
  async ready(): Promise<ReadyResponse> {
    return this.service.ready();
  }

  /** POST /api/cv/old-to-new — Chuyển địa chỉ v1 → v2. */
  async convertOldToNew(body: OldAddressRequest, local?: 'vn' | 'en'): Promise<ConversionAddress[]> {
    return this.convert('/api/cv/old-to-new', body, local);
  }

  /** POST /api/cv/new-to-old — Chuyển địa chỉ v2 → v1. */
  async convertNewToOld(body: NewAddressRequest, local?: 'vn' | 'en'): Promise<ConversionAddress[]> {
    return this.convert('/api/cv/new-to-old', body, local);
  }

  private async convert<T, B>(path: string, body: B, local?: 'vn' | 'en'): Promise<T[]> {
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

  private readonly baseURL: string;
  private readonly timeoutMs: number;
  private readonly headers: Record<string, string>;

  private async parse<T>(res: Response, url: string): Promise<T> {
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

export { VietGeoError, VietGeoValidationError, VietGeoNetworkError };
export type { VietGeoErrorOptions };
