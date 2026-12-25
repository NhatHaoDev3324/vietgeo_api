/**
 * VietGeo Public API - JavaScript / TypeScript SDK
 *
 * Entry point. Re-exports the versioned clients, errors, and types.
 *
 * @example
 * import { VietGeoV1 } from 'vietgeo';
 *
 * const v1 = new VietGeoV1();
 * const provinces = await v1.getProvince();
 */

export { VietGeoV1, VietGeoV2 } from "./client";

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
} from "./types";
