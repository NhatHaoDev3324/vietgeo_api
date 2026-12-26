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
  it("uses separate URLs for the tree and the flat province list", async () => {
    const v1 = new VietGeoV1();
    await v1.tree("vn");
    await v1.getProvince("en");
    expect(mockFetch).toHaveBeenNthCalledWith(
      1,
      "https://vietgeo.nhathaodev.com/api/v1?local=vn",
      expect.anything(),
    );
    expect(mockFetch).toHaveBeenNthCalledWith(
      2,
      "https://vietgeo.nhathaodev.com/api/v1/p?local=en",
      expect.anything(),
    );
  });

  it("fetches districts under a province via getDistrict", async () => {
    const v1 = new VietGeoV1();
    await v1.getDistrict("01", "en");
    expect(mockFetch).toHaveBeenCalledWith(
      "https://vietgeo.nhathaodev.com/api/v1/d/01?local=en",
      expect.anything(),
    );
  });

  it("fetches wards under a district via getWard", async () => {
    const v1 = new VietGeoV1();
    await v1.getWard("001", "vn");
    expect(mockFetch).toHaveBeenCalledWith(
      "https://vietgeo.nhathaodev.com/api/v1/w/001?local=vn",
      expect.anything(),
    );
  });

  it("fetches ward path via getWardPath", async () => {
    const v1 = new VietGeoV1();
    const unit = {
      code: "01",
      name: "Hà Nội",
      full_name: "Thành phố Hà Nội",
      type: "Thành phố",
      slug: "ha-noi",
    };
    const body = {
      province: unit,
      district: { ...unit, code: "001" },
      ward: { ...unit, code: "00016" },
    };
    mockFetch.mockImplementation(() => okJson(body));
    expect((await v1.getWardPath("00016", "vn")).ward.code).toBe("00016");
    expect(mockFetch).toHaveBeenCalledWith(
      "https://vietgeo.nhathaodev.com/api/v1/w/00016/path?local=vn",
      expect.anything(),
    );
  });

  it("fetches district path via getDistrictPath", async () => {
    const v1 = new VietGeoV1();
    const unit = {
      code: "01",
      name: "Hà Nội",
      full_name: "Thành phố Hà Nội",
      type: "Thành phố",
      slug: "ha-noi",
    };
    mockFetch.mockImplementation(() =>
      okJson({ province: unit, district: { ...unit, code: "001" } }),
    );
    expect((await v1.getDistrictPath("001", "vn")).district.code).toBe("001");
    expect(mockFetch).toHaveBeenCalledWith(
      "https://vietgeo.nhathaodev.com/api/v1/d/001/path?local=vn",
      expect.anything(),
    );
  });

  it("converts a province or ward without a district", async () => {
    const v1 = new VietGeoV1();
    await v1.convertV1ToV2({ province_code: "01" });
    await v1.convertV1ToV2({ province_code: "01", ward_code: "00016" });
    expect(mockFetch).toHaveBeenNthCalledWith(
      1,
      expect.any(String),
      expect.objectContaining({ body: '{"province_code":"01"}' }),
    );
    expect(mockFetch).toHaveBeenNthCalledWith(
      2,
      expect.any(String),
      expect.objectContaining({
        body: '{"province_code":"01","ward_code":"00016"}',
      }),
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
  it("fetches wards under a province via getWard", async () => {
    const v2 = new VietGeoV2();
    await v2.getWard("01", "en");
    expect(mockFetch).toHaveBeenCalledWith(
      "https://vietgeo.nhathaodev.com/api/v2/w/01?local=en",
      expect.anything(),
    );
  });

  it("uses separate URLs for the tree and the flat province list", async () => {
    const v2 = new VietGeoV2();
    await v2.tree("vn");
    await v2.getProvince("en");
    expect(mockFetch).toHaveBeenNthCalledWith(
      1,
      "https://vietgeo.nhathaodev.com/api/v2?local=vn",
      expect.anything(),
    );
    expect(mockFetch).toHaveBeenNthCalledWith(
      2,
      "https://vietgeo.nhathaodev.com/api/v2/p?local=en",
      expect.anything(),
    );
  });

  it("fetches ward path via getWardPath", async () => {
    const v2 = new VietGeoV2();
    const unit = {
      code: "01",
      name: "Ha Noi",
      full_name: "Ha Noi City",
      type: "City",
      slug: "ha-noi",
    };
    mockFetch.mockImplementation(() =>
      okJson({ province: unit, ward: { ...unit, code: "26734" } }),
    );
    expect((await v2.getWardPath("26734", "en")).ward.code).toBe("26734");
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
    await expect(v1.getWard("999")).rejects.toBeInstanceOf(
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
    const error = await v1.getWard("bad").catch((e: unknown) => e);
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
