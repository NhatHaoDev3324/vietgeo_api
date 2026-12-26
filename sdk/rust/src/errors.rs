use thiserror::Error;

pub type VietGeoResult<T> = Result<T, VietGeoError>;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum VietGeoError {
    #[error("Dữ liệu không hợp lệ ở trường {field}: {message}")]
    Validation {
        field: &'static str,
        message: &'static str,
    },
    #[error("Không tìm thấy đơn vị có mã hoặc slug '{code}'")]
    NotFound { code: String },
}
