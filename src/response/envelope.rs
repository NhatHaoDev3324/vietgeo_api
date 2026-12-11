use axum::{
    http::{StatusCode, header::CONTENT_TYPE},
    response::{IntoResponse, Response},
};
use serde::Serialize;

use super::{business_code::BusinessCode, error::ApiError, validation::ValidationErrors};

#[derive(Serialize)]
pub(super) struct Envelope<T> {
    success: bool,
    code: BusinessCode,
    message: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<T>,
    #[serde(skip_serializing_if = "ValidationErrors::is_empty")]
    errors: ValidationErrors,
}

impl<T> Envelope<T> {
    pub(super) fn for_code(
        code: BusinessCode,
        message: Option<&'static str>,
        data: Option<T>,
        errors: ValidationErrors,
    ) -> (StatusCode, Self) {
        let (status, default_message) = code.metadata();
        (
            status,
            Self {
                success: status.is_success(),
                code,
                message: message.unwrap_or(default_message),
                data,
                errors,
            },
        )
    }
}

pub struct ApiResponse<T> {
    code: BusinessCode,
    data: Option<T>,
    message: Option<&'static str>,
}

impl<T> ApiResponse<T> {
    pub fn success(data: T) -> Self {
        Self::new(BusinessCode::Success, Some(data))
    }

    pub fn created(data: T) -> Self {
        Self::new(BusinessCode::Created, Some(data))
    }

    pub fn with_message(mut self, message: &'static str) -> Self {
        self.message = Some(message);
        self
    }

    fn new(code: BusinessCode, data: Option<T>) -> Self {
        Self {
            code,
            data,
            message: None,
        }
    }
}

impl ApiResponse<()> {
    pub fn success_without_data() -> Self {
        Self::new(BusinessCode::Success, None)
    }
}

impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> Response {
        let (status, body) = Envelope::for_code(
            self.code,
            self.message,
            self.data,
            ValidationErrors::default(),
        );
        // Serialize before applying the status so a failed serializer cannot produce a 2xx.
        match serde_json::to_vec(&body) {
            Ok(bytes) => (status, [(CONTENT_TYPE, "application/json")], bytes).into_response(),
            Err(_) => ApiError::internal_server_error().into_response(),
        }
    }
}
