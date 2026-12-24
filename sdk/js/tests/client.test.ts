import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest';
import { VietGeoClient } from '../src/client';
import {
  VietGeoError,
  VietGeoNetworkError,
  VietGeoNotFoundError,
  VietGeoValidationError,
  isVietGeoError,
} from '../src/errors';
import type { ProvinceUnit } from '../src/types';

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

describe('VietGeoClient', () => {
  it('uses default base URL', () => {
    const client = new VietGeoClient();
    expect(client.getBaseURL()).toBe('https://api.vietgeo.vn');
  });

  it('supports custom base URL', () => {
    const client = new VietGeoClient({ baseURL: 'http://localhost:3000' });
    expect(client.getBaseURL()).toBe('http://localhost:3000');
  });

  it('GET /api/v1/ returns provinces tree', async () => {
    const body: ProvinceUnit[] = [
      {
        code: '01',
        name: 'Hà Nội',
        full_name: 'Thành phố Hà Nội',
        type: 'Thành phố',
        slug: 'ha-noi',
        districts: [],
        wards: [],
      },
    ];
    mockFetch.mockImplementation(() => okJson(body));

    const client = new VietGeoClient();
    const result = await client.getTreeV1();

    expect(mockFetch).toHaveBeenCalledTimes(1);
    const [url] = mockFetch.mock.calls[0];
    expect(url).toBe('https://api.vietgeo.vn/api/v1/');
    expect(result).toEqual(body);
  });

  it('GET /api/v1/p/01 accepts code and slug', async () => {
    const client = new VietGeoClient();
    await client.getProvinceChildrenV1('01');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v1/p/01', expect.anything());

    await client.getProvinceChildrenV1('ha-noi');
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
    const client = new VietGeoClient();
    const result = await client.getDistrictPathV1('001');
    expect(result).toHaveLength(1);
    expect(result[0]?.district.code).toBe('001');
  });

  it('GET /api/v2/p/01 returns wards', async () => {
    const client = new VietGeoClient();
    await client.getProvinceChildrenV2('01');
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v2/p/01', expect.anything());
  });

  it('POST /api/cv/old-to-new sends JSON body', async () => {
    const client = new VietGeoClient();
    await client.convertOldToNew({ province_code: '01', ward_code: '00016' });
    expect(mockFetch).toHaveBeenCalledTimes(1);
    const [url, init] = mockFetch.mock.calls[0];
    expect(url).toBe('https://api.vietgeo.vn/api/cv/old-to-new');
    expect(init?.method).toBe('POST');
    expect(init?.body).toBe(JSON.stringify({ province_code: '01', ward_code: '00016' }));
  });

  it('GET /api/v1/ supports local=en query', async () => {
    const client = new VietGeoClient();
    await client.getTreeV1({ local: 'en' });
    expect(mockFetch).toHaveBeenCalledWith('https://api.vietgeo.vn/api/v1/?local=en', expect.anything());
  });

  it('throws VietGeoNotFoundError on 404', async () => {
    mockFetch.mockImplementation(() =>
      okJson(
        { success: false, code: 'NOT_FOUND', message: 'Resource not found' },
        404
      )
    );
    const client = new VietGeoClient();
    await expect(client.getTreeV1()).rejects.toBeInstanceOf(VietGeoNotFoundError);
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
    const client = new VietGeoClient();
    await expect(
      client.getTreeV1({ local: 'xx' as LocaleValue })
    ).rejects.toBeInstanceOf(VietGeoValidationError);
  });

  it('throws VietGeoNetworkError on fetch failure', async () => {
    mockFetch.mockRejectedValue(new TypeError('Failed to fetch'));
    const client = new VietGeoClient();
    await expect(client.getTreeV1()).rejects.toBeInstanceOf(VietGeoNetworkError);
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
      await client.getTreeV1();
    } catch (error) {
      expect(isVietGeoError(error)).toBe(true);
      if (error instanceof VietGeoError) {
        expect(error.status).toBe(500);
        expect(error.code).toBe('INTERNAL_SERVER_ERROR');
      }
    }
  });
});

type LocaleValue = 'vn' | 'en';
