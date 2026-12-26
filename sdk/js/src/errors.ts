/** Lỗi tra cứu hoặc dữ liệu đầu vào của SDK offline. */
export type VietGeoError = Error &
  ({ code: "VALIDATION_ERROR"; field: string } | { code: "NOT_FOUND" });

export function invalid(field: string, message: string): never {
  const error: VietGeoError = Object.assign(Error(message), {
    code: "VALIDATION_ERROR" as const,
    field,
  });
  throw error;
}

export function notFound(value: string): never {
  throw Object.assign(Error(`Không tìm thấy đơn vị: ${value}`), {
    code: "NOT_FOUND" as const,
  });
}
