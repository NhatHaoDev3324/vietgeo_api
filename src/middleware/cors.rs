use axum::{
    extract::Request,
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    response::Response,
};

use crate::modules::{CONVERSION_STATUS_HEADER, is_conversion_path};

pub(super) struct Cors<'a> {
    configured: bool,
    origin: Option<&'a HeaderValue>,
    preflight_methods: Option<&'static str>,
}

impl<'a> Cors<'a> {
    pub(super) fn for_request(origins: &'a [HeaderValue], request: &Request) -> Self {
        if origins.is_empty() {
            return Self {
                configured: false,
                origin: None,
                preflight_methods: None,
            };
        }

        let origin = single_header(request.headers(), header::ORIGIN)
            .and_then(|origin| origins.iter().find(|allowed| *allowed == origin));
        let preflight_methods = if origin.is_some() && request.method() == Method::OPTIONS {
            match single_header(request.headers(), header::ACCESS_CONTROL_REQUEST_METHOD)
                .map(HeaderValue::as_bytes)
            {
                Some(b"GET") | Some(b"HEAD") => Some("GET, HEAD"),
                Some(b"POST") if is_conversion_path(request.uri().path()) => Some("POST"),
                _ => None,
            }
        } else {
            None
        };
        Self {
            configured: true,
            origin,
            preflight_methods,
        }
    }

    pub(super) fn is_preflight(&self) -> bool {
        self.preflight_methods.is_some()
    }

    pub(super) fn apply(self, response: &mut Response) {
        let preflight_methods = self
            .preflight_methods
            .filter(|_| response.status() == StatusCode::NO_CONTENT);
        let headers = response.headers_mut();
        if self.configured {
            headers.append(
                header::VARY,
                HeaderValue::from_static("origin, access-control-request-method"),
            );
        }
        if let Some(origin) = self.origin {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin.clone());
            let expose = if headers.contains_key(CONVERSION_STATUS_HEADER) {
                "x-request-id, retry-after, x-conversion-status"
            } else {
                "x-request-id, retry-after"
            };
            headers.insert(
                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                HeaderValue::from_static(expose),
            );
            if let Some(methods) = preflight_methods {
                headers.insert(
                    header::ACCESS_CONTROL_ALLOW_METHODS,
                    HeaderValue::from_static(methods),
                );
                headers.insert(
                    header::ACCESS_CONTROL_ALLOW_HEADERS,
                    HeaderValue::from_static("accept, content-type"),
                );
            }
        }
    }
}

fn single_header(headers: &HeaderMap, name: HeaderName) -> Option<&HeaderValue> {
    let mut values = headers.get_all(name).iter();
    let first = values.next()?;
    values.next().is_none().then_some(first)
}
