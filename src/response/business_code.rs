use axum::http::StatusCode;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(super) enum BusinessCode {
    Success,
    Created,
    BadRequest,
    Unauthorized,
    Forbidden,
    NotFound,
    ProductNotFound,
    UserNotFound,
    MethodNotAllowed,
    Conflict,
    PayloadTooLarge,
    UnsupportedMediaType,
    ValidationError,
    InternalServerError,
    InsufficientStorage,
}

impl BusinessCode {
    pub(super) fn metadata(self) -> (StatusCode, &'static str) {
        match self {
            Self::Success => (StatusCode::OK, "Request succeeded"),
            Self::Created => (StatusCode::CREATED, "Resource created"),
            Self::BadRequest => (StatusCode::BAD_REQUEST, "Invalid request"),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "Authentication required"),
            Self::Forbidden => (StatusCode::FORBIDDEN, "Access denied"),
            Self::NotFound => (StatusCode::NOT_FOUND, "Resource not found"),
            Self::ProductNotFound => (StatusCode::NOT_FOUND, "Product not found"),
            Self::UserNotFound => (StatusCode::NOT_FOUND, "User not found"),
            Self::MethodNotAllowed => (StatusCode::METHOD_NOT_ALLOWED, "Method not allowed"),
            Self::Conflict => (
                StatusCode::CONFLICT,
                "Request conflicts with the current state",
            ),
            Self::PayloadTooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "Request body is too large"),
            Self::UnsupportedMediaType => {
                (StatusCode::UNSUPPORTED_MEDIA_TYPE, "Expected a JSON body")
            }
            Self::ValidationError => (StatusCode::UNPROCESSABLE_ENTITY, "Invalid input data"),
            Self::InternalServerError => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "An internal error occurred",
            ),
            Self::InsufficientStorage => (
                StatusCode::INSUFFICIENT_STORAGE,
                "Unable to store the resource",
            ),
        }
    }
}
