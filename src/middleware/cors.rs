use axum::{
    extract::Request,
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    response::Response,
};

pub(super) struct Cors<'a> {
    configured: bool,
    origin: Option<&'a HeaderValue>,
    preflight: bool,
}

impl<'a> Cors<'a> {
    pub(super) fn for_request(origins: &'a [HeaderValue], request: &Request) -> Self {
        if origins.is_empty() {
            return Self {
                configured: false,
                origin: None,
                preflight: false,
            };
        }

        let origin = single_header(request.headers(), header::ORIGIN)
            .and_then(|origin| origins.iter().find(|allowed| *allowed == origin));
        let preflight = origin.is_some()
            && request.method() == Method::OPTIONS
            && matches!(
                single_header(request.headers(), header::ACCESS_CONTROL_REQUEST_METHOD)
                    .map(HeaderValue::as_bytes),
                Some(b"GET") | Some(b"HEAD")
            );
        Self {
            configured: true,
            origin,
            preflight,
        }
    }

    pub(super) fn is_preflight(&self) -> bool {
        self.preflight
    }

    pub(super) fn apply(self, response: &mut Response) {
        let allowed_preflight = self.preflight && response.status() == StatusCode::NO_CONTENT;
        let headers = response.headers_mut();
        if self.configured {
            headers.append(
                header::VARY,
                HeaderValue::from_static("origin, access-control-request-method"),
            );
        }
        if let Some(origin) = self.origin {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin.clone());
            headers.insert(
                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                HeaderValue::from_static("x-request-id, retry-after"),
            );
            if allowed_preflight {
                headers.insert(
                    header::ACCESS_CONTROL_ALLOW_METHODS,
                    HeaderValue::from_static("GET, HEAD"),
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
