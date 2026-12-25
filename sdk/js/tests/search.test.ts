import { describe, it, expect } from 'vitest';
import { searchUnits, getUnitByCode } from '../src/search';
import type {
  ProvinceBranchV1,
  ProvinceBranchV2,
  WardUnit,
  DistrictBranchV1,
} from '../src/types';

const provinceV1: ProvinceBranchV1 = {
  code: '01',
  name: 'Hà Nội',
  full_name: 'Thành phố Hà Nội',
  type: 'Thành phố',
  slug: 'ha-noi',
  districts: [
    {
      code: '001',
      name: 'Ba Đình',
      full_name: 'Quận Ba Đình',
      type: 'Quận',
      slug: 'ba-dinh',
      wards: [
        {
          code: '00001',
          name: 'Phúc Xá',
          full_name: 'Phường Phúc Xá',
          type: 'Phường',
          slug: 'phuc-xa',
        },
      ],
    },
  ],
};

const provinceV2: ProvinceBranchV2 = {
  code: '79',
  name: 'Hồ Chí Minh',
  full_name: 'Thành phố Hồ Chí Minh',
  type: 'Thành phố',
  slug: 'ho-chi-minh',
  wards: [
    {
      code: '26734',
      name: 'Bến Nghé',
      full_name: 'Phường Bến Nghé',
      type: 'Phường',
      slug: 'ben-nghe',
    },
  ],
};

describe('searchUnits', () => {
  it('finds by exact code', () => {
    const results = searchUnits([provinceV1], '00001', 'v1');
    expect(results).toHaveLength(1);
    expect(results[0]?.code).toBe('00001');
    expect(results[0]?.level).toBe('ward');
  });

  it('finds by name (case insensitive)', () => {
    const results = searchUnits([provinceV1], 'ba đình', 'v1');
    expect(results).toHaveLength(1);
    expect(results[0]?.code).toBe('001');
  });

  it('finds by slug', () => {
    const results = searchUnits([provinceV2], 'ben-nghe', 'v2');
    expect(results).toHaveLength(1);
    expect(results[0]?.code).toBe('26734');
  });

  it('returns empty array for no match', () => {
    const results = searchUnits([provinceV1], 'nonexistent', 'v1');
    expect(results).toEqual([]);
  });

  it('returns empty array for empty keyword', () => {
    const results = searchUnits([provinceV1], '', 'v1');
    expect(results).toEqual([]);
  });

  it('sorts exact code match first', () => {
    const results = searchUnits([provinceV1], '01', 'v1');
    expect(results[0]?.code).toBe('01');
  });
});

describe('getUnitByCode', () => {
  it('finds province by code', () => {
    const result = getUnitByCode([provinceV1], '01', 'v1');
    expect(result).not.toBeNull();
    expect(result?.code).toBe('01');
    expect(result?.level).toBe('province');
  });

  it('finds ward by code in V1', () => {
    const result = getUnitByCode([provinceV1], '00001', 'v1');
    expect(result).not.toBeNull();
    expect(result?.code).toBe('00001');
    expect(result?.level).toBe('ward');
  });

  it('finds ward by code in V2', () => {
    const result = getUnitByCode([provinceV2], '26734', 'v2');
    expect(result).not.toBeNull();
    expect(result?.code).toBe('26734');
    expect(result?.level).toBe('ward');
  });

  it('returns null for missing code', () => {
    const result = getUnitByCode([provinceV1], '99999', 'v1');
    expect(result).toBeNull();
  });
});
