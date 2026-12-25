//! Error handling for VietGeo Public API SDK.

use thiserror::Error;

/// Lỗi không mong muốn từ mạng hoặc HTTP.
#[derive(Debug, Error)]
pub enum VietGeoError {
    /// Lỗi mạng (DNS, TLS, kết nối, timeout, v.v.)
    #[error("network error: {0}")]
    Network(#[from] reqwest::Error),

    /// Lỗi serialize/deserialize JSON.
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Lỗi HTTP trả về status lỗi với envelope nghiệp vụ.
    #[error("API error (status={status}, code={code}): {message}")]
    Api {
        status: u16,
        code: String,
        message: String,
        errors: Option<std::collections::BTreeMap<String, Vec<String>>>,
        url: String,
    },

    /// Lỗi method không được hỗ trợ ở phiên bản API hiện tại.
    #[error("not supported: {message}")]
    NotSupported { message: String, url: String },
}

/// Kết quả kiểu Result của SDK.
pub type VietGeoResult<T> = Result<T, VietGeoError>;

impl VietGeoError {
    /// Tạo lỗi API từ response HTTP và body đã parse.
    pub fn from_response(
        status: u16,
        body: serde_json::Value,
        url: String,
    ) -> Self {
        let code = body
            .get("code")
            .and_then(|v| v.as_str())
            .unwrap_or("UNKNOWN")
            .to_string();
        let message = body
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown error")
            .to_string();
        let errors = body
            .get("errors")
            .and_then(|v| serde_json::from_value(v.clone()).ok());

        Self::Api {
            status,
            code,
            message,
            errors,
            url,
        }
    }

    /// Tạo lỗi NotSupported.
    pub fn not_supported(message: &str, url: &str) -> Self {
        Self::NotSupported {
            message: message.to_string(),
            url: url.to_string(),
        }
    }
}
