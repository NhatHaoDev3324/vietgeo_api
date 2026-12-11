use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

use super::{business_code::BusinessCode, envelope::Envelope, validation::ValidationErrors};

#[derive(Debug)]
pub struct ApiError {
    code: BusinessCode,
    errors: ValidationErrors,
}

impl ApiError {
    fn new(code: BusinessCode) -> Self {
        Self {
            code,
            errors: ValidationErrors::default(),
        }
    }

    pub fn bad_request() -> Self {
        Self::new(BusinessCode::BadRequest)
    }

    pub fn unauthorized() -> Self {
        Self::new(BusinessCode::Unauthorized)
    }

    pub fn forbidden() -> Self {
        Self::new(BusinessCode::Forbidden)
    }

    pub fn not_found() -> Self {
        Self::new(BusinessCode::NotFound)
    }

    pub fn product_not_found() -> Self {
        Self::new(BusinessCode::ProductNotFound)
    }

    pub fn user_not_found() -> Self {
        Self::new(BusinessCode::UserNotFound)
    }

    pub fn method_not_allowed() -> Self {
        Self::new(BusinessCode::MethodNotAllowed)
    }

    pub fn conflict() -> Self {
        Self::new(BusinessCode::Conflict)
    }

    pub fn validation_error(errors: ValidationErrors) -> Self {
        Self {
            code: BusinessCode::ValidationError,
            errors,
        }
    }

    pub fn internal_server_error() -> Self {
        Self::new(BusinessCode::InternalServerError)
    }

    pub fn insufficient_storage() -> Self {
        Self::new(BusinessCode::InsufficientStorage)
    }

    pub(super) fn from_rejection_status(status: StatusCode) -> Self {
        let code = match status {
            StatusCode::BAD_REQUEST => BusinessCode::BadRequest,
            StatusCode::PAYLOAD_TOO_LARGE => BusinessCode::PayloadTooLarge,
            StatusCode::UNSUPPORTED_MEDIA_TYPE => BusinessCode::UnsupportedMediaType,
            StatusCode::UNPROCESSABLE_ENTITY => BusinessCode::ValidationError,
            _ => BusinessCode::InternalServerError,
        };
        Self::new(code)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        // No caller-supplied serializer or internal error value reaches this envelope.
        let (status, body) = Envelope::<()>::for_code(self.code, None, None, self.errors);
        (status, Json(body)).into_response()
    }
}
