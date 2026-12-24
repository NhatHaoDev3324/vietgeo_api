/**
 * VietGeo Public API - HTTP client
 *
 * Thin Fetch-based client with timeout, unified error handling, and typed
 * responses. No business logic lives here; it only talks to the API.
 */

import type {
  ConversionAddress,
  ErrorEnvelope,
  HealthResponse,
  HomeResponse,
  NewAddressRequest,
  OldAddressRequest,
  ProvinceBranchV1,
  ProvinceBranchV2,
  ReadyResponse,
  ValidationError,
  VietGeoErrorOptions,
} from './types';
import {
  createVietGeoError,
  VietGeoError,
  VietGeoNetworkError,
  isVietGeoError,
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

/**
 * Client gọi VietGeo Public API.
 *
 * Sử dụng Fetch API gốc, không phụ thuộc HTTP client nặng. Tất cả lỗi HTTP
 * được chuyển thành VietGeoError hoặc subclasses tương ứng.
 */
export class VietGeoClient {
  private readonly baseURL: string;
  private readonly timeoutMs: number;
  private readonly extraHeaders: Record<string, string>;

  constructor(options: VietGeoClientOptions = {}) {
    this.baseURL = options.baseURL?.replace(/\/+$/, '') ?? DEFAULT_BASE_URL;
    this.timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS;
    this.extraHeaders = options.headers ?? {};
  }

  /** Trả về base URL đang sử dụng. */
  getBaseURL(): string {
    return this.baseURL;
  }

  private async request<T>(
    path: string,
    init: RequestInit = {}
  ): Promise<T> {
    const url = `${this.baseURL}${path}`;
    const controller = new AbortController();
    const timeoutId = setTimeout(() => controller.abort(), this.timeoutMs);

    const headers: Record<string, string> = {
      Accept: 'application/json',
      ...(init.method === 'POST' ? { 'Content-Type': 'application/json' } : {}),
      ...this.extraHeaders,
    };
    if (init.headers) {
      if (init.headers instanceof Headers) {
        init.headers.forEach((value, key) => {
          headers[key] = value;
        });
      } else if (Array.isArray(init.headers)) {
        for (const [key, value] of init.headers) {
          headers[key] = value;
        }
      } else {
        Object.assign(headers, init.headers);
      }
    }

    try {
      const response = await fetch(url, {
        ...init,
        headers,
        signal: controller.signal,
      });

      clearTimeout(timeoutId);

      const responseText = await response.text();
      let body: unknown;
      if (responseText.trim().length > 0) {
        try {
          body = JSON.parse(responseText);
        } catch {
          body = responseText;
        }
      }

      if (!response.ok) {
        const envelope = body as ErrorEnvelope | undefined;
        const options: VietGeoErrorOptions = {
          status: response.status,
          code: envelope?.code ?? `HTTP_${response.status}`,
          message: envelope?.message ?? `HTTP ${response.status}`,
          errors: (envelope as ValidationError | undefined)?.errors,
          body,
          url,
        };
        throw createVietGeoError(options);
      }

      return body as T;
    } catch (error) {
      clearTimeout(timeoutId);
      if (error instanceof VietGeoError || isVietGeoError(error)) {
        throw error;
      }
      if (error instanceof DOMException && error.name === 'AbortError') {
        throw new VietGeoNetworkError(
          `Request timeout after ${this.timeoutMs}ms`,
          error,
          url
        );
      }
      throw new VietGeoNetworkError(
        `Network error: ${error instanceof Error ? error.message : String(error)}`,
        error,
        url
      );
    }
  }

  /* ── Service ── */

  /** GET / — Trang chủ, tương thích. */
  async getHome(): Promise<HomeResponse> {
    return this.request<HomeResponse>('/');
  }

  /** GET /health — Liveness, không truy vấn DB. */
  async getHealth(): Promise<HealthResponse> {
    return this.request<HealthResponse>('/health');
  }

  /** GET /ready — Readiness, kiểm tra DB và dữ liệu. */
  async getReady(): Promise<ReadyResponse> {
    return this.request<ReadyResponse>('/ready');
  }

  /* ── Administrative units v1 ── */

  /** GET /api/v1/ — Toàn bộ cây v1 (tỉnh → huyện → xã). */
  async getTreeV1(options: { local?: Locale } = {}): Promise<ProvinceBranchV1[]> {
    return this.request<ProvinceBranchV1[]>(
      `/api/v1/${this.queryString({ local: options.local })}`
    );
  }

  /** GET /api/v1/p/{code} — Các huyện thuộc tỉnh. */
  async getProvinceChildrenV1(
    code: ProvinceCode,
    options: { local?: Locale } = {}
  ): Promise<DistrictUnit[]> {
    return this.request<DistrictUnit[]>(
      `/api/v1/p/${encodeURIComponent(code)}${this.queryString({ local: options.local })}`
    );
  }

  /** GET /api/v1/d/{code} — Các xã thuộc huyện. */
  async getDistrictChildrenV1(
    code: DistrictCode,
    options: { local?: Locale } = {}
  ): Promise<WardUnit[]> {
    return this.request<WardUnit[]>(
      `/api/v1/d/${encodeURIComponent(code)}${this.queryString({ local: options.local })}`
    );
  }

  /** GET /api/v1/d/{code}/path — Chuỗi cha cấp huyện. */
  async getDistrictPathV1(
    code: DistrictCode,
    options: { local?: Locale } = {}
  ): Promise<AddressPathV1[]> {
    return this.request<AddressPathV1[]>(
      `/api/v1/d/${encodeURIComponent(code)}/path${this.queryString({ local: options.local })}`
    );
  }

  /** GET /api/v1/w/{code}/path — Chuỗi cha cấp xã v1. */
  async getWardPathV1(
    code: WardCode,
    options: { local?: Locale } = {}
  ): Promise<AddressPathV1[]> {
    return this.request<AddressPathV1[]>(
      `/api/v1/w/${encodeURIComponent(code)}/path${this.queryString({ local: options.local })}`
    );
  }

  /* ── Administrative units v2 ── */

  /** GET /api/v2/ — Toàn bộ cây v2 (tỉnh → xã). */
  async getTreeV2(options: { local?: Locale } = {}): Promise<ProvinceBranchV2[]> {
    return this.request<ProvinceBranchV2[]>(
      `/api/v2/${this.queryString({ local: options.local })}`
    );
  }

  /** GET /api/v2/p/{code} — Các xã thuộc tỉnh. */
  async getProvinceChildrenV2(
    code: ProvinceCode,
    options: { local?: Locale } = {}
  ): Promise<WardUnit[]> {
    return this.request<WardUnit[]>(
      `/api/v2/p/${encodeURIComponent(code)}${this.queryString({ local: options.local })}`
    );
  }

  /** GET /api/v2/w/{code}/path — Chuỗi cha cấp xã v2. */
  async getWardPathV2(
    code: WardCode,
    options: { local?: Locale } = {}
  ): Promise<AddressPathV2[]> {
    return this.request<AddressPathV2[]>(
      `/api/v2/w/${encodeURIComponent(code)}/path${this.queryString({ local: options.local })}`
    );
  }

  /* ── Address conversion ── */

  /** POST /api/cv/old-to-new — Chuyển địa chỉ v1 sang v2. */
  async convertOldToNew(
    body: OldAddressRequest,
    options: { local?: Locale } = {}
  ): Promise<ConversionAddress[]> {
    return this.request<ConversionAddress[]>(
      `/api/cv/old-to-new${this.queryString({ local: options.local })}`,
      { method: 'POST', body: JSON.stringify(body) }
    );
  }

  /** POST /api/cv/new-to-old — Chuyển địa chỉ v2 sang v1. */
  async convertNewToOld(
    body: NewAddressRequest,
    options: { local?: Locale } = {}
  ): Promise<ConversionAddress[]> {
    return this.request<ConversionAddress[]>(
      `/api/cv/new-to-old${this.queryString({ local: options.local })}`,
      { method: 'POST', body: JSON.stringify(body) }
    );
  }

  private queryString(params: Record<string, string | undefined>): string {
    const entries = Object.entries(params).filter(([, value]) => value !== undefined);
    if (entries.length === 0) return '';
    return '?' + new URLSearchParams(entries as [string, string][]).toString();
  }
}

export { VietGeoError, VietGeoValidationError, VietGeoNetworkError };
export type { VietGeoErrorOptions };
