import { describe, it, expect, beforeEach, vi } from "vitest";
import { GeoCache } from "../src/cache";

const okJson = (body: unknown, status = 200) =>
  Promise.resolve(
    new Response(JSON.stringify(body), {
      status,
      headers: { "content-type": "application/json" },
    }),
  );

describe("GeoCache", () => {
  let cache: GeoCache;

  beforeEach(() => {
    cache = new GeoCache({ enabled: true, ttlSeconds: 60 });
  });

  it("get returns null for empty cache", () => {
    expect(cache.get<string>("/api/v1/", "vn")).toBeNull();
  });

  it("set then get returns the same data", () => {
    cache.set("/api/v1/", [{ code: "01" }], "vn");
    expect(cache.get("/api/v1/", "vn")).toEqual([{ code: "01" }]);
  });

  it("get returns null when cache disabled", () => {
    const disabled = new GeoCache({ enabled: false, ttlSeconds: 60 });
    disabled.set("/api/v1/", [{ code: "01" }], "vn");
    expect(disabled.get("/api/v1/", "vn")).toBeNull();
  });

  it("delete removes entry", () => {
    cache.set("/api/v1/", [{ code: "01" }], "vn");
    cache.delete("/api/v1/", "vn");
    expect(cache.get("/api/v1/", "vn")).toBeNull();
  });

  it("clear removes all entries", () => {
    cache.set("/api/v1/", [{ code: "01" }], "vn");
    cache.set("/api/v2/", [{ code: "79" }], "vn");
    cache.clear();
    expect(cache.get("/api/v1/", "vn")).toBeNull();
    expect(cache.get("/api/v2/", "vn")).toBeNull();
  });

  it("size returns number of entries", () => {
    expect(cache.size()).toBe(0);
    cache.set("/api/v1/", [{ code: "01" }], "vn");
    cache.set("/api/v2/", [{ code: "79" }], "vn");
    expect(cache.size()).toBe(2);
  });

  it("fetch calls fn and caches result", async () => {
    const fn = vi.fn().mockResolvedValue([{ code: "01" }]);
    const result = await cache.fetch("/api/v1/", "vn", fn);
    expect(result).toEqual([{ code: "01" }]);
    expect(fn).toHaveBeenCalledTimes(1);

    // Second call uses cache, fn not called again
    const result2 = await cache.fetch("/api/v1/", "vn", fn);
    expect(result2).toEqual([{ code: "01" }]);
    expect(fn).toHaveBeenCalledTimes(1);
  });

  it("fetch deduplicates concurrent calls", async () => {
    let resolveDeferred: (value: { code: string }[]) => void = () => {};
    const deferred = new Promise<{ code: string }[]>((resolve) => {
      resolveDeferred = resolve;
    });
    let callCount = 0;
    const fn = vi.fn().mockImplementation(() => {
      callCount++;
      setImmediate(() => resolveDeferred([{ code: "01" }]));
      return deferred;
    });

    const [a, b] = await Promise.all([
      cache.fetch("/api/v1/", "vn", fn),
      cache.fetch("/api/v1/", "vn", fn),
    ]);

    expect(a).toEqual([{ code: "01" }]);
    expect(b).toEqual([{ code: "01" }]);
    expect(callCount).toBe(1);
    expect(fn).toHaveBeenCalledTimes(1);
  });

  it("fetch bypasses cache when disabled", async () => {
    const disabled = new GeoCache({ enabled: false, ttlSeconds: 60 });
    const fn = vi.fn().mockResolvedValue([{ code: "01" }]);
    await disabled.fetch("/api/v1/", "vn", fn);
    await disabled.fetch("/api/v1/", "vn", fn);
    expect(fn).toHaveBeenCalledTimes(2);
  });
});
