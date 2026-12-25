/**
 * VietGeo Public API - Error classes
 *
 * Unified error handling for all SDK methods. Every error carries the HTTP
 * status, backend business code, and optional validation errors.
 */

import type { VietGeoErrorOptions } from "./types";

export class VietGeoError extends Error {
  readonly status: number;
  readonly code: string;
  readonly errors?: Record<string, string[]>;
  readonly body: unknown;
  readonly url: string;
  readonly isVietGeoError = true;

  constructor(options: VietGeoErrorOptions) {
    super(options.message);
    this.name = "VietGeoError";
    this.status = options.status;
    this.code = options.code;
    this.errors = options.errors;
    this.body = options.body;
    this.url = options.url;
  }

  toJSON(): Record<string, unknown> {
    return {
      name: this.name,
      message: this.message,
      status: this.status,
      code: this.code,
      errors: this.errors,
      body: this.body,
      url: this.url,
    };
  }
}

export class VietGeoValidationError extends VietGeoError {
  constructor(
    options: Omit<VietGeoErrorOptions, "code"> & { code: "VALIDATION_ERROR" },
  ) {
    super(options);
    this.name = "VietGeoValidationError";
  }
}

export class VietGeoNotFoundError extends VietGeoError {
  constructor(
    options: Omit<VietGeoErrorOptions, "code"> & { code: "NOT_FOUND" },
  ) {
    super(options);
    this.name = "VietGeoNotFoundError";
  }
}

export class VietGeoRateLimitedError extends VietGeoError {
  readonly retryAfter?: number;

  constructor(
    options: Omit<VietGeoErrorOptions, "code"> & {
      code: "RATE_LIMITED";
      retryAfter?: number;
    },
  ) {
    super(options);
    this.name = "VietGeoRateLimitedError";
    this.retryAfter = options.retryAfter;
  }
}

export class VietGeoServerBusyError extends VietGeoError {
  readonly retryAfter?: number;

  constructor(
    options: Omit<VietGeoErrorOptions, "code"> & {
      code: "SERVER_BUSY";
      retryAfter?: number;
    },
  ) {
    super(options);
    this.name = "VietGeoServerBusyError";
    this.retryAfter = options.retryAfter;
  }
}

export class VietGeoDatasetUnavailableError extends VietGeoError {
  constructor(
    options: Omit<VietGeoErrorOptions, "code"> & {
      code: "DATASET_UNAVAILABLE";
    },
  ) {
    super(options);
    this.name = "VietGeoDatasetUnavailableError";
  }
}

export class VietGeoNotSupportedError extends VietGeoError {
  constructor(
    options: Omit<VietGeoErrorOptions, "code"> & { code: "NOT_SUPPORTED" },
  ) {
    super(options);
    this.name = "VietGeoNotSupportedError";
  }
}

export class VietGeoNetworkError extends Error {
  readonly cause: unknown;
  readonly url: string;
  readonly isVietGeoNetworkError = true;

  constructor(message: string, cause: unknown, url: string) {
    super(message);
    this.name = "VietGeoNetworkError";
    this.cause = cause;
    this.url = url;
  }
}

export function isVietGeoError(error: unknown): error is VietGeoError {
  return (
    error instanceof VietGeoError ||
    (error as { isVietGeoError?: boolean })?.isVietGeoError === true
  );
}

export function isVietGeoNetworkError(
  error: unknown,
): error is VietGeoNetworkError {
  return error instanceof VietGeoNetworkError;
}

export function createVietGeoError(options: VietGeoErrorOptions): VietGeoError {
  switch (options.code) {
    case "VALIDATION_ERROR":
      return new VietGeoValidationError(
        options as Omit<VietGeoErrorOptions, "code"> & {
          code: "VALIDATION_ERROR";
        },
      );
    case "NOT_FOUND":
      return new VietGeoNotFoundError(
        options as Omit<VietGeoErrorOptions, "code"> & { code: "NOT_FOUND" },
      );
    case "RATE_LIMITED":
      return new VietGeoRateLimitedError(
        options as Omit<VietGeoErrorOptions, "code"> & {
          code: "RATE_LIMITED";
          retryAfter?: number;
        },
      );
    case "SERVER_BUSY":
      return new VietGeoServerBusyError(
        options as Omit<VietGeoErrorOptions, "code"> & {
          code: "SERVER_BUSY";
          retryAfter?: number;
        },
      );
    case "DATASET_UNAVAILABLE":
      return new VietGeoDatasetUnavailableError(
        options as Omit<VietGeoErrorOptions, "code"> & {
          code: "DATASET_UNAVAILABLE";
        },
      );
    case "NOT_SUPPORTED":
      return new VietGeoNotSupportedError(
        options as Omit<VietGeoErrorOptions, "code"> & {
          code: "NOT_SUPPORTED";
        },
      );
    default:
      return new VietGeoError(options);
  }
}
