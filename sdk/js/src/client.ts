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
  DistrictPathV1,
  DistrictUnit,
  NewAddressRequest,
  OldAddressRequest,
  ProvinceUnit,
  ProvinceV1,
  ProvinceV2,
  WardUnit,
  VietGeoErrorOptions,
} from "./types";
import {
  createVietGeoError,
  VietGeoError,
  VietGeoNetworkError,
  VietGeoNotFoundError,
  VietGeoValidationError,
} from "./errors";
import { buildNewToOld, buildOldToNew } from "./convert";

const DEFAULT_BASE_URL = "https://vietgeo.nhathaodev.com";
const DEFAULT_TIMEOUT_MS = 10_000;

/** Base class cho các client gọi API, xử lý fetch + parse lỗi. */
abstract class BaseClient {
  protected readonly baseURL = DEFAULT_BASE_URL;
  protected readonly timeoutMs = DEFAULT_TIMEOUT_MS;

  protected async get<T>(path: string, local?: "vn" | "en"): Promise<T> {
    const url = new URL(`${this.baseURL}${path}`);
    if (local) url.searchParams.set("local", local);
    let res: Response;
    try {
      res = await fetch(url.toString(), {
        signal: AbortSignal.timeout(this.timeoutMs),
      });
    } catch {
      throw new VietGeoNetworkError(
        "Network request failed",
        undefined,
        url.toString(),
      );
    }
    return this.parse<T>(res, url.toString());
  }

  protected async post<T, B>(
    path: string,
    body: B,
    local?: "vn" | "en",
  ): Promise<T[]> {
    const url = new URL(`${this.baseURL}${path}`);
    if (local) url.searchParams.set("local", local);
    let res: Response;
    try {
      res = await fetch(url.toString(), {
        method: "POST",
        signal: AbortSignal.timeout(this.timeoutMs),
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
    } catch {
      throw new VietGeoNetworkError(
        "Network request failed",
        undefined,
        url.toString(),
      );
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
      const errorBody = body as {
        code?: string;
        message?: string;
        errors?: Record<string, string[]>;
      };
      throw createVietGeoError({
        status: res.status,
        code: errorBody.code ?? "UNKNOWN",
        message: errorBody.message ?? "Request failed",
        errors: errorBody.errors,
        body,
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
 * const provinces = await v1.getProvince();
 */
export class VietGeoV1 extends BaseClient {
  /** GET /api/v1 — Toàn bộ cây v1 (tỉnh → huyện → xã). */
  async tree(local?: "vn" | "en"): Promise<ProvinceV1[]> {
    return this.get<ProvinceV1[]>("/api/v1", local);
  }

  /** GET /api/v1/p — Danh sách tỉnh, thành phố, không kèm đơn vị con. */
  async getProvince(local?: "vn" | "en"): Promise<ProvinceUnit[]> {
    return this.get<ProvinceUnit[]>("/api/v1/p", local);
  }

  /** GET /api/v1/d/{code} — Huyện thuộc tỉnh có mã hoặc slug đã cho. */
  async getDistrict(
    province: string,
    local?: "vn" | "en",
  ): Promise<DistrictUnit[]> {
    return this.get<DistrictUnit[]>(
      `/api/v1/d/${encodeURIComponent(province)}`,
      local,
    );
  }

  /** GET /api/v1/w/{code} — Xã thuộc huyện có mã hoặc slug đã cho. */
  async getWard(district: string, local?: "vn" | "en"): Promise<WardUnit[]> {
    return this.get<WardUnit[]>(
      `/api/v1/w/${encodeURIComponent(district)}`,
      local,
    );
  }

  /** GET /api/v1/d/{code}/path — Chuỗi tổ tiên cấp huyện. */
  async getDistrictPath(
    code: string,
    local?: "vn" | "en",
  ): Promise<DistrictPathV1> {
    return this.get<DistrictPathV1>(
      `/api/v1/d/${encodeURIComponent(code)}/path`,
      local,
    );
  }

  /** GET /api/v1/w/{code}/path — Chuỗi tổ tiên cấp xã. */
  async getWardPath(code: string, local?: "vn" | "en"): Promise<AddressPathV1> {
    return this.get<AddressPathV1>(
      `/api/v1/w/${encodeURIComponent(code)}/path`,
      local,
    );
  }

  /** POST /api/cv/old-to-new — Chuyển địa chỉ v1 → v2. */
  async convertV1ToV2(
    body: OldAddressRequest,
    local?: "vn" | "en",
  ): Promise<ConversionAddress[]> {
    return this.post<ConversionAddress, OldAddressRequest>(
      "/api/cv/old-to-new",
      buildOldToNew(body),
      local,
    );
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
 * const provinces = await v2.getProvince('en');
 */
export class VietGeoV2 extends BaseClient {
  /** GET /api/v2 — Toàn bộ cây v2 (tỉnh → xã). */
  async tree(local?: "vn" | "en"): Promise<ProvinceV2[]> {
    return this.get<ProvinceV2[]>("/api/v2", local);
  }

  /** GET /api/v2/p — Danh sách tỉnh, thành phố, không kèm đơn vị con. */
  async getProvince(local?: "vn" | "en"): Promise<ProvinceUnit[]> {
    return this.get<ProvinceUnit[]>("/api/v2/p", local);
  }

  /** GET /api/v2/w/{code} — Xã thuộc tỉnh có mã hoặc slug đã cho. */
  async getWard(province: string, local?: "vn" | "en"): Promise<WardUnit[]> {
    return this.get<WardUnit[]>(
      `/api/v2/w/${encodeURIComponent(province)}`,
      local,
    );
  }

  /** GET /api/v2/w/{code}/path — Chuỗi tổ tiên cấp xã. */
  async getWardPath(code: string, local?: "vn" | "en"): Promise<AddressPathV2> {
    return this.get<AddressPathV2>(
      `/api/v2/w/${encodeURIComponent(code)}/path`,
      local,
    );
  }

  /** POST /api/cv/new-to-old — Chuyển địa chỉ v2 → v1. */
  async convertV2ToV1(
    body: NewAddressRequest,
    local?: "vn" | "en",
  ): Promise<ConversionAddress[]> {
    return this.post<ConversionAddress, NewAddressRequest>(
      "/api/cv/new-to-old",
      buildNewToOld(body),
      local,
    );
  }
}

export {
  VietGeoError,
  VietGeoValidationError,
  VietGeoNotFoundError,
  VietGeoNetworkError,
};
export type { VietGeoErrorOptions };
