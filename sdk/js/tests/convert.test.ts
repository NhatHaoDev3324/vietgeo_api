import { describe, it, expect } from "vitest";
import { buildOldToNew, buildNewToOld } from "../src/convert";
import type { OldAddressRequest, NewAddressRequest } from "../src/types";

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
    const result = buildOldToNew(oldBody);
    expect(result).toEqual({
      province_code: "01",
      district_code: "001",
      ward_code: "00016",
    });
  });
});

describe("buildNewToOld", () => {
  it("builds body for V2 to V1 conversion", () => {
    const result = buildNewToOld(newBody);
    expect(result).toEqual({
      province_code: "01",
      ward_code: "26734",
    });
  });
});
