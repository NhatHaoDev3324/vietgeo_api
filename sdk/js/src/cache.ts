/** Cache trong bộ nhớ với TTL và deduplicate request đồng thời. */

type CacheEntry<T> = {
  data: T;
  expiry: number;
};

interface PendingRequest {
  promise: Promise<unknown>;
  expiry: number;
}

/** Cấu hình cache. */
export interface CacheOptions {
  /** Thời gian cache tính bằng giây. 0 = không hết hạn. */
  ttlSeconds: number;
  /** Bật/tắt cache. */
  enabled: boolean;
}

/** Cache đơn giản lưu trữ trong bộ nhớ (Map). */
export class GeoCache {
  private readonly cache = new Map<string, CacheEntry<unknown>>();
  private readonly pending = new Map<string, PendingRequest>();
  private readonly options: Required<CacheOptions>;

  constructor(options: CacheOptions) {
    this.options = {
      enabled: options.enabled,
      ttlSeconds: options.ttlSeconds,
    };
  }

  /** Khóa cache được chuẩn hóa. */
  private key(path: string, local?: string): string {
    return `${local ?? "vn"}:${path}`;
  }

  /** Lấy dữ liệu từ cache nếu còn hiệu lực. */
  get<T>(path: string, local?: string): T | null {
    if (!this.options.enabled) return null;

    const entry = this.cache.get(this.key(path, local));
    if (!entry) return null;

    const now = Date.now();
    if (this.options.ttlSeconds > 0 && now > entry.expiry) {
      this.cache.delete(this.key(path, local));
      return null;
    }

    return entry.data as T;
  }

  /** Lưu dữ liệu vào cache. */
  set<T>(path: string, data: T, local?: string): void {
    if (!this.options.enabled) return;

    const expiry =
      this.options.ttlSeconds > 0
        ? Date.now() + this.options.ttlSeconds * 1000
        : Infinity;

    this.cache.set(this.key(path, local), { data, expiry });
  }

  /** Xóa một khóa khỏi cache. */
  delete(path: string, local?: string): void {
    this.cache.delete(this.key(path, local));
  }

  /** Xóa toàn bộ cache. */
  clear(): void {
    this.cache.clear();
  }

  /** Chạy một hàm fetch với deduplicate: cùng key cùng lúc chỉ gọi một lần. */
  async fetch<T>(
    path: string,
    local: string | undefined,
    fn: () => Promise<T>,
  ): Promise<T> {
    if (!this.options.enabled) return fn();

    const cacheKey = this.key(path, local);

    const cached = this.get<T>(path, local);
    if (cached !== null) return cached;

    const pending = this.pending.get(cacheKey);
    if (pending) return pending.promise as Promise<T>;

    const promise = (async () => {
      try {
        const result = await fn();
        this.set(path, result, local);
        return result;
      } finally {
        this.pending.delete(cacheKey);
      }
    })();

    this.pending.set(cacheKey, { promise, expiry: Infinity });
    return promise as Promise<T>;
  }

  /** Trả về số lượng mục đang lưu trong cache. */
  size(): number {
    return this.cache.size;
  }
}
