import { describe, it, expect, beforeEach, vi } from 'vitest';
import { VietGeo } from '../src/VietGeo';
import {
  VietGeoError,
  VietGeoNotFoundError,
  VietGeoNetworkError,
  VietGeoNotSupportedError,
} from '../src/errors';
import type { ProvinceBranchV1, ProvinceBranchV2 } from '../src/types';

const mockFetch = vi.fn();
globalThis.fetch = mockFetch as unknown as typeof fetch;

const okJson = (body: unknown, status = 200) =>
  Promise.resolve(
    new Response(JSON.stringify(body), {
      status,
      headers: { 'content-type': 'application/json' },
    })
  );

const provinceV1: ProvinceBranchV1 = {
  code: '01',
  name: 'Hà Nội',
  full_name: 'Thành phố Hà Nội',
  type: 'Thành phố',
  slug: 'ha-noi',
  districts: [],
};

const provinceV2: ProvinceBranchV2 = {
  code: '79',
  name: 'Hồ Chí Minh',
  full_name: 'Thành phố Hồ Chí Minh',
  type: 'Thành phố',
  slug: 'ho-chi-minh',
  wards: [],
};

beforeEach(() => {
  mockFetch.mockClear();
  mockFetch.mockImplementation(() => okJson([]));
  vi.restoreAllMocks();
});

describe('VietGeo constructor', () => {
  it('accepts version string', () => {
    const geo = new VietGeo('v1');
    expect(geo.version).toBe('v1');
    expect(geo.local).toBe('vn');
  });

  it('accepts version string v2', () => {
    const geo = new VietGeo('v2');
    expect(geo.version).toBe('v2');
  });

  it('accepts config object', () => {
    const geo = new VietGeo({
      version: 'v2',
      local: 'en',
      cache: false,
    });
    expect(geo.version).toBe('v2');
    expect(geo.local).toBe('en');
  });

  it('defaults cache to true', () => {
    const geo = new VietGeo('v1');
    expect(geo.cache.size()).toBe(0);
  });
});

describe('VietGeo provinces', () => {
  it('fetches V1 provinces', async () => {
    mockFetch.mockImplementation(() => okJson([provinceV1]));
    const geo = new VietGeo('v1');
    const result = await geo.provinces();
    expect(mockFetch).toHaveBeenCalledWith(
      'https://api.vietgeo.vn/api/v1/?local=vn',
      expect.anything()
    );
    expect(result).toEqual({ version: 'v1', data: [provinceV1] });
  });

  it('fetches V2 provinces', async () => {
    mockFetch.mockImplementation(() => okJson([provinceV2]));
    const geo = new VietGeo('v2');
    const result = await geo.provinces('en');
    expect(mockFetch).toHaveBeenCalledWith(
      'https://api.vietgeo.vn/api/v2/?local=en',
      expect.anything()
    );
    expect(result).toEqual({ version: 'v2', data: [provinceV2] });
  });

  it('caches provinces result', async () => {
    mockFetch.mockImplementation(() => okJson([provinceV1]));
    const geo = new VietGeo('v1');
    await geo.provinces();
    await geo.provinces();
    expect(mockFetch).toHaveBeenCalledTimes(1);
  });
});

describe('VietGeo children (V1 districts / V2 wards)', () => {
  it('fetches V1 districts via children', async () => {
    mockFetch.mockImplementation(() => okJson([]));
    const geo = new VietGeo('v1');
    await geo.children('01');
    expect(mockFetch).toHaveBeenCalledWith(
      'https://api.vietgeo.vn/api/v1/p/01?local=vn',
      expect.anything()
    );
  });

  it('fetches V2 wards via children', async () => {
    mockFetch.mockImplementation(() => okJson([]));
    const geo = new VietGeo('v2');
    await geo.children('79');
    expect(mockFetch).toHaveBeenCalledWith(
      'https://api.vietgeo.vn/api/v2/p/79?local=vn',
      expect.anything()
    );
  });

  it('throws NotSupportedError when districtPath called on V2', async () => {
    const geo = new VietGeo('v2');
    await expect(geo.districtPath('01')).rejects.toBeInstanceOf(
      VietGeoNotSupportedError
    );
  });
});

describe('VietGeo path', () => {
  it('fetches V1 ward path', async () => {
    mockFetch.mockImplementation(() => okJson([]));
    const geo = new VietGeo('v1');
    await geo.path('00016');
    expect(mockFetch).toHaveBeenCalledWith(
      'https://api.vietgeo.vn/api/v1/w/00016/path?local=vn',
      expect.anything()
    );
  });

  it('fetches V2 ward path', async () => {
    mockFetch.mockImplementation(() => okJson([]));
    const geo = new VietGeo('v2');
    await geo.path('26734');
    expect(mockFetch).toHaveBeenCalledWith(
      'https://api.vietgeo.vn/api/v2/w/26734/path?local=vn',
      expect.anything()
    );
  });
});

describe('VietGeo search', () => {
  it('searches by code from cached provinces', async () => {
    mockFetch.mockImplementation(() => okJson([provinceV1]));
    const geo = new VietGeo('v1');
    const results = await geo.search('01');
    expect(results).toHaveLength(1);
    expect(results[0]?.code).toBe('01');
  });

  it('searches by name', async () => {
    mockFetch.mockImplementation(() => okJson([provinceV1]));
    const geo = new VietGeo('v1');
    const results = await geo.search('Hà Nội');
    expect(results).toHaveLength(1);
    expect(results[0]?.name).toBe('Hà Nội');
  });
});

describe('VietGeo getUnit', () => {
  it('finds unit by code from cached provinces', async () => {
    mockFetch.mockImplementation(() => okJson([provinceV1]));
    const geo = new VietGeo('v1');
    const result = await geo.getUnit('01');
    expect(result).not.toBeNull();
    expect(result?.code).toBe('01');
  });

  it('returns null for missing code', async () => {
    mockFetch.mockImplementation(() => okJson([provinceV1]));
    const geo = new VietGeo('v1');
    const result = await geo.getUnit('99999');
    expect(result).toBeNull();
  });
});

describe('VietGeo convert', () => {
  it('converts V1 to V2', async () => {
    mockFetch.mockImplementation(() => okJson([]));
    const geo = new VietGeo('v1');
    await geo.convert(
      { province_code: '01', district_code: '001', ward_code: '00016' },
      { from: 'v1', to: 'v2' }
    );
    expect(mockFetch).toHaveBeenCalledWith(
      'https://api.vietgeo.vn/api/cv/old-to-new?local=vn',
      expect.objectContaining({ method: 'POST' })
    );
  });

  it('converts V2 to V1', async () => {
    mockFetch.mockImplementation(() => okJson([]));
    const geo = new VietGeo('v2');
    await geo.convert(
      { province_code: '01', ward_code: '26734' },
      { from: 'v2', to: 'v1' }
    );
    expect(mockFetch).toHaveBeenCalledWith(
      'https://api.vietgeo.vn/api/cv/new-to-old?local=vn',
      expect.objectContaining({ method: 'POST' })
    );
  });

  it('throws when from equals to', async () => {
    const geo = new VietGeo('v1');
    await expect(
      geo.convert(
        { province_code: '01', ward_code: '26734' },
        { from: 'v1', to: 'v1' }
      )
    ).rejects.toThrow();
  });
});

describe('VietGeo error handling', () => {
  it('throws VietGeoNetworkError on fetch failure', async () => {
    mockFetch.mockRejectedValue(new TypeError('Failed to fetch'));
    const geo = new VietGeo('v1');
    await expect(geo.provinces()).rejects.toBeInstanceOf(VietGeoNetworkError);
  });

  it('throws VietGeoNotFoundError on 404', async () => {
    mockFetch.mockImplementation(() =>
      okJson(
        { success: false, code: 'NOT_FOUND', message: 'Not found' },
        404
      )
    );
    const geo = new VietGeo('v1');
    await expect(geo.provinces()).rejects.toBeInstanceOf(VietGeoNotFoundError);
  });

  it('throws VietGeoError on 500', async () => {
    mockFetch.mockImplementation(() =>
      okJson(
        { success: false, code: 'INTERNAL_SERVER_ERROR', message: 'Error' },
        500
      )
    );
    const geo = new VietGeo('v1');
    await expect(geo.provinces()).rejects.toBeInstanceOf(VietGeoError);
  });
});
