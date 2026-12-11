mod business_code;
mod envelope;
mod error;
mod extractors;
mod validation;

pub use envelope::ApiResponse;
pub use error::ApiError;
pub use extractors::{ApiJson, ApiPath, ApiQuery};
pub use validation::ValidationErrors;

pub type ApiResult<T> = Result<ApiResponse<T>, ApiError>;
