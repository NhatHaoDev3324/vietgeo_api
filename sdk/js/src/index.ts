/**
 * VietGeo Public API - JavaScript / TypeScript SDK
 *
 * Entry point. Re-exports client, errors, and types.
 *
 * @example
 * import { VietGeoV1, VietGeoV2, VietGeoClient } from 'vietgeo';
 *
 * const v1 = new VietGeoV1();
 * const tree = await v1.tree();
 */

export { VietGeoV1 } from './client';
export type { VietGeoV1 } from './client';
export { VietGeoV2 } from './client';
export type { VietGeoV2 } from './client';
export { VietGeoClient } from './client';
export type { VietGeoClient } from './client';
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
