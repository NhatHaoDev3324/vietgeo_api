import { describe, expect, it, vi } from "vitest";
import { VietGeoV1, VietGeoV2 } from "../src/index.js";

const codes = (units: { code: string }[]) => units.map(({ code }) => code);

describe("Danh mục offline", () => {
  it("đọc đủ hai cây và danh sách tỉnh phẳng khi mạng bị chặn", () => {
    vi.stubGlobal("fetch", () => {
      throw Error("Không được gọi mạng");
    });
    try {
      const old = VietGeoV1.tree();
      const current = VietGeoV2.tree();
      expect(old).toHaveLength(63);
      expect(old.flatMap((p) => p.districts)).toHaveLength(696);
      expect(
        old.flatMap((p) => p.districts.flatMap((d) => d.wards)),
      ).toHaveLength(10035);
      expect(current).toHaveLength(34);
      expect(current.flatMap((p) => p.wards)).toHaveLength(3321);
      expect(VietGeoV1.getProvince()[0]).toEqual({
        code: "01",
        name: "Hà Nội",
        full_name: "Thành phố Hà Nội",
        type: "Thành phố",
        slug: "ha-noi",
      });
      expect(VietGeoV2.getProvince("en")[0]).toEqual({
        code: "01",
        name: "Ha Noi",
        full_name: "Ha Noi City",
        type: "Centrally Governed City",
        slug: "ha-noi",
      });
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("tra theo mã hoặc slug, phân biệt cha rỗng với cha không tồn tại", () => {
    expect(VietGeoV1.getDistrict("ha-noi")[0].code).toBe("001");
    expect(VietGeoV1.getWard("1")).toEqual(VietGeoV1.getWard("760"));
    expect(VietGeoV1.getWard("bach-long-vi")).toEqual([]);
    expect(VietGeoV2.getWard("ha-noi", "en")[0].full_name).toBe("Ba Dinh Ward");
    expect(() => VietGeoV1.getWard("999")).toThrowError(
      expect.objectContaining({ code: "NOT_FOUND" }),
    );
    expect(() => VietGeoV2.getWard("1")).toThrowError(
      expect.objectContaining({ code: "VALIDATION_ERROR" }),
    );
    expect(() => VietGeoV2.getWard("ha-noi\n")).toThrowError(
      expect.objectContaining({ code: "VALIDATION_ERROR" }),
    );
  });

  it("hợp nhất đơn vị con của các huyện trùng slug theo thứ tự mã", () => {
    const first = VietGeoV1.getWard("708");
    const second = VietGeoV1.getWard("942");
    const merged = codes(VietGeoV1.getWard("chau-thanh"));
    expect(merged).toEqual([...merged].sort());
    expect(merged).toEqual(
      expect.arrayContaining([first[0].code, second[0].code]),
    );
  });

  it("trả đúng cấp cha và không làm bẩn dữ liệu các lượt gọi sau", () => {
    expect(VietGeoV1.getDistrictPath("001").province.code).toBe("01");
    const old = VietGeoV1.getWardPath("00016");
    expect(old.district.code).toBe("001");
    expect(old.ward.name).toBe("Ngọc Hà");
    old.ward.name = "sửa ở ứng dụng";
    expect(VietGeoV1.getWardPath("00016").ward.name).toBe("Ngọc Hà");
    expect(VietGeoV2.getWardPath("00004").province.code).toBe("01");
    expect(() => VietGeoV2.getWardPath("ba-dinh")).toThrowError(
      expect.objectContaining({ code: "VALIDATION_ERROR" }),
    );
  });
});

describe("Chuyển đổi offline", () => {
  it("giữ đủ đích khi tách phường và tra ngược được tiền thân", () => {
    const result = VietGeoV1.convertV1ToV2({
      province_code: "01",
      ward_code: "00016",
    });
    expect(result.status).toBe("mapped");
    expect(result.targets.map(({ ward }) => ward?.code)).toEqual([
      "00004",
      "00008",
    ]);
    const reverse = VietGeoV2.convertV2ToV1(
      { province_code: "01", ward_code: "00004" },
      "en",
    );
    expect(
      reverse.targets.find(({ ward }) => ward?.code === "00004"),
    ).toMatchObject({ district: { code: "001" }, ward: { name: "Truc Bach" } });
  });

  it("giữ trạng thái thiếu dữ liệu và phép đổi ở đúng cấp", () => {
    expect(
      VietGeoV1.convertV1ToV2({ province_code: "01", district_code: "001" }),
    ).toEqual({
      status: "no_mapping",
      targets: [],
    });
    expect(VietGeoV1.convertV1ToV2({ province_code: "01" }).targets).toEqual([
      { province: VietGeoV2.getProvince()[0] },
    ]);
    expect(
      VietGeoV1.convertV1ToV2({ province_code: "31", district_code: "318" })
        .targets[0].ward?.code,
    ).toBe("11948");
    expect(
      VietGeoV2.convertV2ToV1({ province_code: "37", ward_code: "14698" })
        .status,
    ).toBe("incomplete");
  });

  it("từ chối mã sai, không tồn tại hoặc không cùng địa chỉ", () => {
    expect(() => VietGeoV1.convertV1ToV2("bad" as never)).toThrowError(
      expect.objectContaining({ code: "VALIDATION_ERROR", field: "body" }),
    );
    expect(() =>
      VietGeoV1.convertV1ToV2({
        province_code: "01",
        district_code: "002",
        ward_code: "00016",
      }),
    ).toThrowError(
      expect.objectContaining({ code: "VALIDATION_ERROR", field: "ward_code" }),
    );
    expect(() =>
      VietGeoV2.convertV2ToV1({ province_code: "96", ward_code: "00004" }),
    ).toThrowError(
      expect.objectContaining({ code: "VALIDATION_ERROR", field: "ward_code" }),
    );
    expect(() =>
      VietGeoV1.convertV1ToV2({
        province_code: "01",
        district_code: "999",
        ward_code: "00016",
      }),
    ).toThrowError(expect.objectContaining({ code: "NOT_FOUND" }));
    expect(() =>
      VietGeoV1.convertV1ToV2({ province_code: "０１" }),
    ).toThrowError(
      expect.objectContaining({
        code: "VALIDATION_ERROR",
        field: "province_code",
      }),
    );
  });
});
