import { describe, it, expect } from "vitest";
import {
  buildOldToNew,
  buildNewToOld,
  resolveConversionOptions,
} from "../src/convert";
import type {
  ConversionOptions,
  OldAddressRequest,
  NewAddressRequest,
} from "../src/types";

const oldBody: OldAddressRequest = {
  province_code: "01",
  district_code: "001",
  ward_code: "00016",
};

const newBody: NewAddressRequest = {
  province_code: "01",
  ward_code: "26734",
};

describe("buildOldToNew", () => {
  it("builds body for V1 to V2 conversion", () => {
    const result = buildOldToNew(oldBody, { from: "v1", to: "v2" });
    expect(result).toEqual({
      province_code: "01",
      district_code: "001",
      ward_code: "00016",
    });
  });

  it("handles null district_code", () => {
    const body: OldAddressRequest = {
      province_code: "01",
      district_code: null,
      ward_code: null,
    };
    const result = buildOldToNew(body, { from: "v1", to: "v2" });
    expect(result.district_code).toBeNull();
    expect(result.ward_code).toBeNull();
  });
});

describe("buildNewToOld", () => {
  it("builds body for V2 to V1 conversion", () => {
    const result = buildNewToOld(newBody, { from: "v2", to: "v1" });
    expect(result).toEqual({
      province_code: "01",
      ward_code: "26734",
    });
  });
});

describe("resolveConversionOptions", () => {
  it("returns options as-is when valid", () => {
    const options: ConversionOptions = { from: "v1", to: "v2" };
    expect(resolveConversionOptions(options)).toEqual(options);
  });

  it("throws when from equals to", () => {
    expect(() => resolveConversionOptions({ from: "v1", to: "v1" })).toThrow(
      "Cannot convert from v1 to v1",
    );
  });
});
