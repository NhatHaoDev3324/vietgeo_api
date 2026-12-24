import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { VietGeoV1, VietGeoV2, VietGeoClient } from '../src/client';
import {
  VietGeoError,
  VietGeoNetworkError,
  VietGeoNotFoundError,
  VietGeoValidationError,
  isVietGeoError,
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

beforeEach(() => {
  mockFetch.mockClear();
  mockFetch.mockImplementation(() => okJson([]));
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe('VietGeoV1', () => {
  it('uses default base URL', () => {
    const v1 = new VietGeoV1();
    // @ts-ignore
    expect(v1.baseURL).toBe('https://api.vietgeo.vn');
  });

  it('supports custom base URL', () => {
    const v1 = new VietGeoV1({ baseURL: 'http://localhost:3000' });
    // @ts-ignore
    expect(v1.baseURL).toBe('http://localhost:3000');
  });

  it('GET /api/v1/ returns provinces tree', async () => {
    const body: ProvinceBranchV1[] = [];
    mockFetch.mockImplementation(() => okJson(body));

    const v1 = new VietGeoV1();
    const result = await v1.tree();

    expect(mockFetch).toHaveBeenCalledTimes(1);
    const [url] = mockFetch.mock.calls[0];
    expect(url).toBe('https://api.vietgeo.vn/api/v1/');
    expect(result).toEqual(body);
  });

  it('GET /api/v1/p/01 accepts code and slug', async () => {
    const v1 = new VietGeoV1();
    await v1.children('01');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v1/p/01', expect.anything());

    await v1.children('ha-noi');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v1/p/ha-noi', expect.anything());
  });

  it('GET /api/v1/d/{code}/path returns path', async () => {
    mockFetch.mockImplementation(() =>
      okJson([
        {
          code: '01',
          name: 'Hà Nội',
          full_name: 'Thành phố Hà Nội',
          type: 'Thành phố',
          slug: 'ha-noi',
          district: {
            code: '001',
            name: 'Ba Đình',
            full_name: 'Quận Ba Đình',
            type: 'Quận',
            slug: 'ba-dinh',
          },
        },
      ])
    );
    const v1 = new VietGeoV1();
    const result = await v1.districtPath('001');
    expect(result).toHaveLength(1);
    expect(result[0]?.district.code).toBe('001');
  });

  it('GET /api/v1/w/{code}/path returns path', async () => {
    const v1 = new VietGeoV1();
    await v1.wardPath('00016');
    expect(mockFetch).toHaveBeenCalledWith(
      'https://api.vietgeo.vn/api/v1/w/00016/path',
      expect.anything()
    );
  });

  it('GET /api/v1/ supports local=en query', async () => {
    const v1 = new VietGeoV1();
    await v1.tree('en');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v1/?local=en', expect.anything());
  });

  it('throws VietGeoNotFoundError on 404', async () => {
    mockFetch.mockImplementation(() =>
      okJson(
        { success: false, code: 'NOT_FOUND', message: 'Resource not found' },
        404
      )
    );
    const v1 = new VietGeoV1();
    await expect(v1.tree()).rejects.toBeInstanceOf(VietGeoNotFoundError);
  });

  it('throws VietGeoValidationError on 422', async () => {
    mockFetch.mockImplementation(() =>
      okJson(
        {
          success: false,
          code: 'VALIDATION_ERROR',
          message: 'Invalid input data',
          errors: { local: ['Use vn or en'] },
        },
        422
      )
    );
    const v1 = new VietGeoV1();
    await expect(
      v1.tree('xx' as 'vn' | 'en')
    ).rejects.toBeInstanceOf(VietGeoValidationError);
  });

  it('throws VietGeoNetworkError on fetch failure', async () => {
    mockFetch.mockRejectedValue(new TypeError('Failed to fetch'));
    const v1 = new VietGeoV1();
    await expect(v1.tree()).rejects.toBeInstanceOf(VietGeoNetworkError);
  });

  it('getProvince() calls tree()', async () => {
    const body: ProvinceBranchV1[] = [{ code: '01', name: 'Hà Nội', full_name: '', type: '', slug: '', districts: [], wards: [] }];
    mockFetch.mockImplementation(() => okJson(body));
    const v1 = new VietGeoV1();
    const result = await v1.getProvince();
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v1/', expect.anything());
    expect(result).toEqual(body);
  });

  it('getDistrict() calls children()', async () => {
    const v1 = new VietGeoV1();
    await v1.getDistrict('01');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v1/p/01', expect.anything());
  });

  it('getWard() calls wardPath()', async () => {
    const v1 = new VietGeoV1();
    await v1.getWard('00016');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v1/w/00016/path', expect.anything());
  });

  it('getDistrictPath() calls districtPath()', async () => {
    const v1 = new VietGeoV1();
    await v1.getDistrictPath('001');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v1/d/001/path', expect.anything());
  });

  it('getWardPath() calls wardPath()', async () => {
    const v1 = new VietGeoV1();
    await v1.getWardPath('00016');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v1/w/00016/path', expect.anything());
  });
});

describe('VietGeoV2', () => {
  it('GET /api/v2/ returns provinces tree', async () => {
    const body: ProvinceBranchV2[] = [];
    mockFetch.mockImplementation(() => okJson(body));

    const v2 = new VietGeoV2();
    const result = await v2.tree();

    expect(mockFetch).toHaveBeenCalledTimes(1);
    const [url] = mockFetch.mock.calls[0];
    expect(url).toBe('https://api.vietgeo.vn/api/v2/');
    expect(result).toEqual(body);
  });

  it('GET /api/v2/p/01 returns wards', async () => {
    const v2 = new VietGeoV2();
    await v2.children('01');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v2/p/01', expect.anything());
  });

  it('GET /api/v2/w/{code}/path returns path', async () => {
    const v2 = new VietGeoV2();
    await v2.wardPath('00016');
    expect(mockFetch).toHaveBeenCalledWith(
      'https://api.vietgeo.vn/api/v2/w/00016/path',
      expect.anything()
    );
  });

  it('GET /api/v2/ supports local=en query', async () => {
    const v2 = new VietGeoV2();
    await v2.tree('en');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v2/?local=en', expect.anything());
  });

  it('throws VietGeoNotFoundError on 404', async () => {
    mockFetch.mockImplementation(() =>
      okJson(
        { success: false, code: 'NOT_FOUND', message: 'Resource not found' },
        404
      )
    );
    const v2 = new VietGeoV2();
    await expect(v2.tree()).rejects.toBeInstanceOf(VietGeoNotFoundError);
  });

  it('getProvince() calls tree()', async () => {
    const body: ProvinceBranchV2[] = [{ code: '01', name: 'Hà Nội', full_name: '', type: '', slug: '', wards: [] }];
    mockFetch.mockImplementation(() => okJson(body));
    const v2 = new VietGeoV2();
    const result = await v2.getProvince();
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v2/', expect.anything());
    expect(result).toEqual(body);
  });

  it('getWard() calls children()', async () => {
    const v2 = new VietGeoV2();
    await v2.getWard('01');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v2/p/01', expect.anything());
  });

  it('getWardPath() calls wardPath()', async () => {
    const v2 = new VietGeoV2();
    await v2.getWardPath('00016');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v2/w/00016/path', expect.anything());
  });
});

describe('VietGeoClient', () => {
  it('has v1 and v2 properties', () => {
    const client = new VietGeoClient();
    expect(client.v1).toBeInstanceOf(VietGeoV1);
    expect(client.v2).toBeInstanceOf(VietGeoV2);
  });

  it('GET /api/cv/old-to-new sends JSON body', async () => {
    const client = new VietGeoClient();
    await client.convertOldToNew({ province_code: '01', ward_code: '00016' });
    expect(mockFetch).toHaveBeenCalledTimes(1);
    const [url, init] = mockFetch.mock.calls[0];
    expect(url).toBe('https://api.vietgeo.vn/api/cv/old-to-new');
    expect(init?.method).toBe('POST');
    expect(init?.body).toBe(JSON.stringify({ province_code: '01', ward_code: '00016' }));
  });

  it('GET /api/cv/new-to-old sends JSON body', async () => {
    const client = new VietGeoClient();
    await client.convertNewToOld({ province_code: '01', ward_code: '00004' });
    expect(mockFetch).toHaveBeenCalledTimes(1);
    const [url, init] = mockFetch.mock.calls[0];
    expect(url).toBe('https://api.vietgeo.vn/api/cv/new-to-old');
    expect(init?.method).toBe('POST');
    expect(init?.body).toBe(JSON.stringify({ province_code: '01', ward_code: '00004' }));
  });

  it('service endpoints work', async () => {
    mockFetch.mockImplementation(() => okJson({ success: true, code: 'OK', message: '', data: {} }));
    const client = new VietGeoClient();
    await client.home();
    await client.health();
    await client.ready();
    expect(mockFetch).toHaveBeenCalledTimes(3);
  });

  it('throws VietGeoNetworkError on fetch failure', async () => {
    mockFetch.mockRejectedValue(new TypeError('Failed to fetch'));
    const client = new VietGeoClient();
    await expect(client.convertOldToNew({ province_code: '01', ward_code: '00016' })).rejects.toBeInstanceOf(
      VietGeoNetworkError
    );
  });

  it('parses error body on 500', async () => {
    mockFetch.mockImplementation(() =>
      okJson(
        {
          success: false,
          code: 'INTERNAL_SERVER_ERROR',
          message: 'An internal error occurred',
        },
        500
      )
    );
    const client = new VietGeoClient();
    try {
      await client.convertOldToNew({ province_code: '01', ward_code: '00016' });
    } catch (error) {
      expect(isVietGeoError(error)).toBe(true);
      if (error instanceof VietGeoError) {
        expect(error.status).toBe(500);
        expect(error.code).toBe('INTERNAL_SERVER_ERROR');
      }
    }
  });
});
