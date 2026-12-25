import { describe, it, expect, beforeEach, vi } from "vitest";
import { VietGeoV1, VietGeoV2 } from "../src/client";
import {
  VietGeoError,
  VietGeoNotFoundError,
  VietGeoNetworkError,
  VietGeoValidationError,
} from "../src/errors";

const mockFetch = vi.fn();
globalThis.fetch = mockFetch as unknown as typeof fetch;

const okJson = (body: unknown, status = 200) =>
  Promise.resolve(
    new Response(JSON.stringify(body), {
      status,
      headers: { "content-type": "application/json" },
    }),
  );

beforeEach(() => {
  mockFetch.mockClear();
  mockFetch.mockImplementation(() => okJson([]));
});

describe("VietGeoV1", () => {
  it("fetches full tree via tree and getProvince", async () => {
    const v1 = new VietGeoV1();
    await v1.tree("vn");
    await v1.getProvince("en");
    expect(mockFetch).toHaveBeenNthCalledWith(
      1,
      "https://vietgeo.nhathaodev.com/api/v1/?local=vn",
      expect.anything(),
    );
    expect(mockFetch).toHaveBeenNthCalledWith(
      2,
      "https://vietgeo.nhathaodev.com/api/v1/?local=en",
      expect.anything(),
    );
  });

  it("fetches districts via getDistrict", async () => {
    const v1 = new VietGeoV1();
    await v1.getDistrict("01", "vn");
    expect(mockFetch).toHaveBeenCalledWith(
      "https://vietgeo.nhathaodev.com/api/v1/p/01?local=vn",
      expect.anything(),
    );
  });

  it("fetches ward path via getWard and getWardPath", async () => {
    const v1 = new VietGeoV1();
    await v1.getWard("00016", "vn");
    await v1.getWardPath("00016", "vn");
    expect(mockFetch).toHaveBeenNthCalledWith(
      1,
      "https://vietgeo.nhathaodev.com/api/v1/w/00016/path?local=vn",
      expect.anything(),
    );
    expect(mockFetch).toHaveBeenNthCalledWith(
      2,
      "https://vietgeo.nhathaodev.com/api/v1/w/00016/path?local=vn",
      expect.anything(),
    );
  });

  it("fetches district path via getDistrictPath", async () => {
    const v1 = new VietGeoV1();
    await v1.getDistrictPath("001", "vn");
    expect(mockFetch).toHaveBeenCalledWith(
      "https://vietgeo.nhathaodev.com/api/v1/d/001/path?local=vn",
      expect.anything(),
    );
  });

  it("converts V1 to V2 with normalized body", async () => {
    const v1 = new VietGeoV1();
    await v1.convertV1ToV2(
      { province_code: "01", district_code: "001", ward_code: "00016" },
      "vn",
    );
    expect(mockFetch).toHaveBeenCalledWith(
      "https://vietgeo.nhathaodev.com/api/cv/old-to-new?local=vn",
      expect.objectContaining({
        method: "POST",
        body: JSON.stringify({
          province_code: "01",
          district_code: "001",
          ward_code: "00016",
        }),
      }),
    );
  });
});

describe("VietGeoV2", () => {
  it("fetches full tree via tree and getProvince", async () => {
    const v2 = new VietGeoV2();
    await v2.tree("vn");
    await v2.getProvince("en");
    expect(mockFetch).toHaveBeenNthCalledWith(
      1,
      "https://vietgeo.nhathaodev.com/api/v2/?local=vn",
      expect.anything(),
    );
    expect(mockFetch).toHaveBeenNthCalledWith(
      2,
      "https://vietgeo.nhathaodev.com/api/v2/?local=en",
      expect.anything(),
    );
  });

  it("fetches wards via getWard", async () => {
    const v2 = new VietGeoV2();
    await v2.getWard("01", "vn");
    expect(mockFetch).toHaveBeenCalledWith(
      "https://vietgeo.nhathaodev.com/api/v2/p/01?local=vn",
      expect.anything(),
    );
  });

  it("fetches ward path via getWardPath", async () => {
    const v2 = new VietGeoV2();
    await v2.getWardPath("26734", "en");
    expect(mockFetch).toHaveBeenCalledWith(
      "https://vietgeo.nhathaodev.com/api/v2/w/26734/path?local=en",
      expect.anything(),
    );
  });

  it("converts V2 to V1", async () => {
    const v2 = new VietGeoV2();
    await v2.convertV2ToV1({ province_code: "01", ward_code: "26734" }, "vn");
    expect(mockFetch).toHaveBeenCalledWith(
      "https://vietgeo.nhathaodev.com/api/cv/new-to-old?local=vn",
      expect.objectContaining({
        method: "POST",
        body: JSON.stringify({
          province_code: "01",
          ward_code: "26734",
        }),
      }),
    );
  });
});

describe("error handling", () => {
  it("throws VietGeoNetworkError on fetch failure", async () => {
    mockFetch.mockRejectedValue(new TypeError("Failed to fetch"));
    const v1 = new VietGeoV1();
    await expect(v1.tree()).rejects.toBeInstanceOf(VietGeoNetworkError);
  });

  it("throws VietGeoNotFoundError on 404", async () => {
    mockFetch.mockImplementation(() =>
      okJson({ success: false, code: "NOT_FOUND", message: "Not found" }, 404),
    );
    const v1 = new VietGeoV1();
    await expect(v1.getDistrict("99")).rejects.toBeInstanceOf(
      VietGeoNotFoundError,
    );
  });

  it("throws VietGeoValidationError on 400", async () => {
    mockFetch.mockImplementation(() =>
      okJson(
        {
          success: false,
          code: "VALIDATION_ERROR",
          message: "Invalid input data",
          errors: { province_code: ["invalid"] },
        },
        400,
      ),
    );
    const v1 = new VietGeoV1();
    const error = await v1.getDistrict("bad").catch((e: unknown) => e);
    expect(error).toBeInstanceOf(VietGeoValidationError);
    expect((error as VietGeoError).errors).toEqual({
      province_code: ["invalid"],
    });
  });

  it("throws VietGeoError on 500", async () => {
    mockFetch.mockImplementation(() =>
      okJson(
        { success: false, code: "INTERNAL_SERVER_ERROR", message: "Error" },
        500,
      ),
    );
    const v2 = new VietGeoV2();
    await expect(v2.tree()).rejects.toBeInstanceOf(VietGeoError);
  });
});
