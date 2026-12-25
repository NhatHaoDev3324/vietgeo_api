/**
 * VietGeo Public API - JavaScript / TypeScript SDK
 *
 * Entry point. Re-exports the main VietGeo class, errors, and types.
 *
 * @example
 * import VietGeo from 'vietgeo';
 *
 * const geo = new VietGeo('v1');
 * const provinces = await geo.provinces();
 */

export { VietGeo } from "./VietGeo";
export { VietGeoV1, VietGeoV2, VietGeoClient } from "./client";

export {
  VietGeoError,
  VietGeoValidationError,
  VietGeoNotFoundError,
  VietGeoNotSupportedError,
  VietGeoNetworkError,
  createVietGeoError,
  isVietGeoError,
  isVietGeoNetworkError,
} from "./errors";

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
  DistrictPathV1,
  ChildrenResult,
  ProvinceTree,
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
  VietGeoConfig,
  UnitMatch,
  ConversionOptions,
  ApiVersion,
} from "./types";
