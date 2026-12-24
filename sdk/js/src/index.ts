/**
 * VietGeo Public API - JavaScript / TypeScript SDK
 *
 * Entry point. Re-exports client, errors, and types.
 *
 * @example
 * import { VietGeoClient } from 'vietgeo';
 *
 * const client = new VietGeoClient();
 * const v1 = await client.v1.tree();
 * const v2 = await client.v2.tree();
 */

export { VietGeoClient } from './client';
export type { VietGeoV1Client } from './client';
export type { VietGeoV2Client } from './client';
export {
  VietGeoError,
  VietGeoValidationError,
  VietGeoNotFoundError,
  VietGeoRateLimitedError,
  VietGeoServerBusyError,
  VietGeoDatasetUnavailableError,
  VietGeoNetworkError,
  createVietGeoError,
  isVietGeoError,
  isVietGeoNetworkError,
} from './errors';

export type {
  Locale,
  ProvinceCode,
  DistrictCode,
  WardCode,
  ConversionStatus,
  UnitFields,
  ProvinceUnit,
  DistrictUnit,
  WardUnit,
  ProvinceBranchV1,
  DistrictBranchV1,
  ProvinceBranchV2,
  AddressPathV1,
  AddressPathV2,
  ConversionAddress,
  OldAddressRequest,
  NewAddressRequest,
  ErrorEnvelope,
  ValidationError,
  SuccessEnvelope,
  HealthResponse,
  ReadyResponse,
  HomeResponse,
  VietGeoErrorOptions,
  VietGeoClientOptions,
} from './types';
