/**
 * VietGeo Public API - Main client class.
 *
 * Single entry point for both V1 and V2 API versions.
 *
 * @example
 * import VietGeo from 'vietgeo';
 *
 * const geo = new VietGeo('v1');
 * const tree = await geo.provinces();
 * if (tree.version === 'v1') {
 *   console.log(tree.data[0].districts[0].name);
 * }
 *
 * @example
 * import VietGeo from 'vietgeo';
 *
 * const geo = new VietGeo({ version: 'v2', local: 'vn', cache: true });
 * const children = await geo.children('79');
 * console.log(children.data[0].name);
 */

import type {
  AddressPathV1,
  AddressPathV2,
  ChildrenResult,
  ConversionAddress,
  DistrictBranchV1,
  DistrictPathV1,
  NewAddressRequest,
  OldAddressRequest,
  ProvinceBranchV1,
  ProvinceBranchV2,
  ProvinceTree,
  UnitMatch,
  VietGeoErrorOptions,
  WardUnit,
} from "./types";
import type { ApiVersion, ConversionOptions, VietGeoConfig } from "./types";
import {
  createVietGeoError,
  VietGeoError,
  VietGeoNetworkError,
  VietGeoNotFoundError,
  VietGeoNotSupportedError,
  VietGeoValidationError,
} from "./errors";
import { GeoCache } from "./cache";
import { getUnitByCode, searchUnits } from "./search";
import {
  buildNewToOld,
  buildOldToNew,
  resolveConversionOptions,
} from "./convert";
import {
  ENDPOINTS as V1_ENDPOINTS,
  VERSION as V1_VERSION,
} from "./versions/v1";
import {
  ENDPOINTS as V2_ENDPOINTS,
  VERSION as V2_VERSION,
} from "./versions/v2";

const DEFAULT_BASE_URL = "https://api.vietgeo.vn";
const DEFAULT_TIMEOUT_MS = 10_000;

/** Kết quả normalize từ constructor. */
interface ResolvedConfig {
  baseURL: string;
  timeoutMs: number;
  local: "vn" | "en";
  cache: boolean;
  cacheTTLSeconds: number;
  headers: Record<string, string>;
  version: ApiVersion;
}

/** Base HTTP client (thin wrapper around fetch). */
class BaseClient {
  protected readonly baseURL: string;
  protected readonly timeoutMs: number;
  protected readonly headers: Record<string, string>;

  constructor(config: ResolvedConfig) {
    this.baseURL = config.baseURL.replace(/\/+$/, "");
    this.timeoutMs = config.timeoutMs;
    this.headers = config.headers;
  }

  protected async requestGet<T>(path: string, local?: "vn" | "en"): Promise<T> {
    const url = new URL(`${this.baseURL}${path}`);
    if (local) url.searchParams.set("local", local);
    let res: Response;
    try {
      res = await fetch(url.toString(), {
        signal: AbortSignal.timeout(this.timeoutMs),
        headers: this.headers,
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

  protected async requestPost<T, B>(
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
        headers: { "Content-Type": "application/json", ...this.headers },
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

/** Version-specific configuration. */
interface VersionConfig {
  version: ApiVersion;
  endpoints: {
    provinces: string;
    districts?: (code: string) => string;
    wards?: (code: string) => string;
    wardPath: (code: string) => string;
    districtPath?: (code: string) => string;
  };
}

/** Main VietGeo client. Supports V1 and V2 API versions. */
export class VietGeo extends BaseClient {
  /** Phiên bản dữ liệu đang sử dụng. */
  readonly version: ApiVersion;

  /** Ngôn ngữ phản hồi hiện tại. */
  readonly local: "vn" | "en";

  /** Cache trong bộ nhớ. */
  readonly cache: GeoCache;

  /** Cấu hình phiên bản đang sử dụng. */
  private readonly versionConfig: VersionConfig;

  /**
   * Tạo client VietGeo.
   *
   * @param versionOrConfig Hoặc là `"v1"`, `"v2"`, hoặc đối tượng cấu hình đầy đủ.
   */
  constructor(versionOrConfig: ApiVersion | VietGeoConfig = "v1") {
    const config = VietGeo.resolveConfig(versionOrConfig);
    super(config);

    this.version = config.version;
    this.local = config.local;
    this.cache = new GeoCache({
      enabled: config.cache,
      ttlSeconds: config.cacheTTLSeconds,
    });

    this.versionConfig =
      this.version === "v1"
        ? {
            version: V1_VERSION,
            endpoints: {
              provinces: V1_ENDPOINTS.provinces,
              districts: V1_ENDPOINTS.districts,
              wards: undefined,
              wardPath: V1_ENDPOINTS.wardPath,
              districtPath: V1_ENDPOINTS.districtPath,
            },
          }
        : {
            version: V2_VERSION,
            endpoints: {
              provinces: V2_ENDPOINTS.provinces,
              districts: undefined,
              wards: V2_ENDPOINTS.wards,
              wardPath: V2_ENDPOINTS.wardPath,
              districtPath: undefined,
            },
          };
  }

  /** Chuẩn hóa đầu vào constructor thành cấu hình nội bộ. */
  private static resolveConfig(
    input: ApiVersion | VietGeoConfig,
  ): ResolvedConfig {
    if (typeof input === "string") {
      return {
        baseURL: DEFAULT_BASE_URL,
        timeoutMs: DEFAULT_TIMEOUT_MS,
        local: "vn",
        cache: true,
        cacheTTLSeconds: 0,
        headers: {},
        version: input,
      };
    }

    return {
      baseURL: input.baseURL ?? DEFAULT_BASE_URL,
      timeoutMs: input.timeoutMs ?? DEFAULT_TIMEOUT_MS,
      local: input.local ?? "vn",
      cache: input.cache ?? true,
      cacheTTLSeconds: input.cacheTTLSeconds ?? 0,
      headers: input.headers ?? {},
      version: input.version ?? "v1",
    };
  }

  /** Lấy toàn bộ cây tỉnh theo phiên bản hiện tại. Có cache. */
  async provinces(local?: "vn" | "en"): Promise<ProvinceTree> {
    const locale = local ?? this.local;
    const path = this.versionConfig.endpoints.provinces;

    const data = await this.cache.fetch<
      ProvinceBranchV1[] | ProvinceBranchV2[]
    >(path, locale, async () => {
      return this.requestGet<ProvinceBranchV1[] | ProvinceBranchV2[]>(
        path,
        locale,
      );
    });

    if (this.version === "v1") {
      return { version: "v1", data: data as ProvinceBranchV1[] };
    }
    return { version: "v2", data: data as ProvinceBranchV2[] };
  }

  /** Lấy cấp con của tỉnh: huyện (V1) hoặc xã (V2). Có cache. */
  async children(code: string, local?: "vn" | "en"): Promise<ChildrenResult> {
    const locale = local ?? this.local;

    if (this.version === "v1") {
      const path = this.versionConfig.endpoints.districts!(code);
      const data = await this.cache.fetch<DistrictBranchV1[]>(
        path,
        locale,
        async () => {
          return this.requestGet<DistrictBranchV1[]>(path, locale);
        },
      );
      return { version: "v1", data };
    }

    const path = this.versionConfig.endpoints.wards!(code);
    const data = await this.cache.fetch<WardUnit[]>(path, locale, async () => {
      return this.requestGet<WardUnit[]>(path, locale);
    });
    return { version: "v2", data };
  }

  /** Lấy đường dẫn tổ tiên cấp xã/phường. Có cache. */
  async path(
    code: string,
    local?: "vn" | "en",
  ): Promise<AddressPathV1[] | AddressPathV2[]> {
    const locale = local ?? this.local;
    const path = this.versionConfig.endpoints.wardPath(code);

    return this.cache.fetch<AddressPathV1[] | AddressPathV2[]>(
      path,
      locale,
      async () => {
        return this.requestGet<AddressPathV1[] | AddressPathV2[]>(path, locale);
      },
    );
  }

  /** Lấy đường dẫn tổ tiên cấp huyện (chỉ V1). Có cache. */
  async districtPath(
    code: string,
    local?: "vn" | "en",
  ): Promise<DistrictPathV1[]> {
    if (this.version !== "v1") {
      throw new VietGeoNotSupportedError({
        status: 400,
        code: "NOT_SUPPORTED",
        message: "districtPath() is only available in V1 API version",
        url: this.baseURL,
      });
    }

    const locale = local ?? this.local;
    const path = this.versionConfig.endpoints.districtPath!(code);

    return this.cache.fetch<DistrictPathV1[]>(path, locale, async () => {
      return this.requestGet<DistrictPathV1[]>(path, locale);
    });
  }

  /**
   * Tìm kiếm địa giới theo mã, tên, hoặc slug.
   * Dữ liệu được tìm kiếm trong cây đã fetch qua `provinces()`.
   * Nếu chưa có dữ liệu trong cache, sẽ fetch toàn bộ tỉnh trước.
   */
  async search(keyword: string, local?: "vn" | "en"): Promise<UnitMatch[]> {
    const locale = local ?? this.local;

    // Đảm bảo có dữ liệu tỉnh trong cache
    const tree = await this.provinces(locale);

    if (tree.version === "v1") {
      return searchUnits(tree.data as ProvinceBranchV1[], keyword, "v1");
    }
    // Flatten V2 provinces + wards for search
    const allUnits: UnitMatch[] = [];
    for (const p of tree.data as ProvinceBranchV2[]) {
      allUnits.push({
        code: p.code,
        name: p.name,
        full_name: p.full_name,
        type: p.type,
        slug: p.slug,
        level: "province",
        version: "v2",
      });
      for (const w of p.wards) {
        allUnits.push({
          code: w.code,
          name: w.name,
          full_name: w.full_name,
          type: w.type,
          slug: w.slug,
          level: "ward",
          version: "v2",
        });
      }
    }
    const kw = keyword.trim().toLowerCase();
    return allUnits.filter(
      (u) =>
        u.code === kw ||
        u.name.toLowerCase().includes(kw) ||
        u.full_name.toLowerCase().includes(kw) ||
        u.slug.includes(kw),
    );
  }

  /**
   * Lấy thông tin đơn vị hành chính theo mã.
   * Tìm kiếm trong cây dữ liệu đã cache.
   */
  async getUnit(code: string, local?: "vn" | "en"): Promise<UnitMatch | null> {
    const locale = local ?? this.local;

    const tree = await this.provinces(locale);

    if (tree.version === "v1") {
      return getUnitByCode(tree.data as ProvinceBranchV1[], code, "v1");
    }
    // V2: search manually
    for (const p of tree.data as ProvinceBranchV2[]) {
      if (p.code === code) {
        return {
          code: p.code,
          name: p.name,
          full_name: p.full_name,
          type: p.type,
          slug: p.slug,
          level: "province",
          version: "v2",
        };
      }
      for (const w of p.wards) {
        if (w.code === code) {
          return {
            code: w.code,
            name: w.name,
            full_name: w.full_name,
            type: w.type,
            slug: w.slug,
            level: "ward",
            version: "v2",
          };
        }
      }
    }
    return null;
  }

  /**
   * Chuyển đổi địa chỉ giữa V1 và V2.
   *
   * @param body Dữ liệu địa chỉ cần chuyển đổi.
   * @param options Tuỳ chọn { from: 'v1' | 'v2', to: 'v1' | 'v2' }.
   * @param local Ngôn ngữ phản hồi.
   */
  async convert(
    body: OldAddressRequest | NewAddressRequest,
    options: ConversionOptions,
    local?: "vn" | "en",
  ): Promise<ConversionAddress[]> {
    const { from, to } = resolveConversionOptions(options);
    const locale = local ?? this.local;

    if (from === "v1" && to === "v2") {
      const request = buildOldToNew(body as OldAddressRequest, options);
      return this.requestPost<ConversionAddress, OldAddressRequest>(
        "/api/cv/old-to-new",
        request,
        locale,
      );
    }

    if (from === "v2" && to === "v1") {
      const request = buildNewToOld(body as NewAddressRequest, options);
      return this.requestPost<ConversionAddress, NewAddressRequest>(
        "/api/cv/new-to-old",
        request,
        locale,
      );
    }

    throw new VietGeoNotSupportedError({
      status: 400,
      code: "NOT_SUPPORTED",
      message: `Conversion from ${from} to ${to} is not supported`,
      url: `${this.baseURL}/api/cv`,
    });
  }
}

export {
  VietGeoError,
  VietGeoValidationError,
  VietGeoNotFoundError,
  VietGeoNotSupportedError,
  VietGeoNetworkError,
};
export type { VietGeoErrorOptions };
