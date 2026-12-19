use serde::Serialize;

pub(super) enum Status {
    Ok,
    Ready,
}

#[derive(Serialize)]
pub(super) struct StatusResponse {
    status: &'static str,
    version: &'static str,
}

impl From<Status> for StatusResponse {
    fn from(status: Status) -> Self {
        let status = match status {
            Status::Ok => "ok",
            Status::Ready => "ready",
        };
        Self {
            status,
            version: env!("CARGO_PKG_VERSION"),
        }
    }
}
