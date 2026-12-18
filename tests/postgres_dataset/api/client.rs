use serde_json::Value;
use std::net::SocketAddr;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::timeout,
};

use crate::suite::harness::WAIT;

pub(super) struct Client {
    pub(super) address: SocketAddr,
    connection: BufReader<TcpStream>,
}

impl Client {
    pub(super) async fn connect(address: SocketAddr) -> Self {
        let stream = timeout(WAIT, TcpStream::connect(address))
            .await
            .unwrap()
            .unwrap();
        stream.set_nodelay(true).unwrap();
        Self {
            address,
            connection: BufReader::new(stream),
        }
    }

    pub(super) async fn request(&mut self, method: &str, path: &str, status: u16) -> Value {
        self.request_with_json(method, path, status, None).await
    }

    async fn request_with_json(
        &mut self,
        method: &str,
        path: &str,
        status: u16,
        json: Option<&str>,
    ) -> Value {
        self.request_with_conversion_status(method, path, status, json)
            .await
            .0
    }

    async fn request_with_conversion_status(
        &mut self,
        method: &str,
        path: &str,
        status: u16,
        json: Option<&str>,
    ) -> (Value, Option<String>) {
        let request = match json {
            Some(body) => format!(
                "{method} {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                self.address,
                body.len()
            ),
            None => format!("{method} {path} HTTP/1.1\r\nHost: {}\r\n\r\n", self.address),
        };
        let connection = &mut self.connection;
        let (code, content_type, body, conversion_status) = timeout(WAIT, async {
            connection
                .get_mut()
                .write_all(request.as_bytes())
                .await
                .expect("write HTTP request");
            let mut line = String::new();
            connection
                .read_line(&mut line)
                .await
                .expect("read HTTP status");
            let code = line
                .split_ascii_whitespace()
                .nth(1)
                .and_then(|code| code.parse::<u16>().ok());
            let mut length = None;
            let mut content_type = None;
            let mut conversion_status = None;
            loop {
                line.clear();
                let bytes = connection
                    .read_line(&mut line)
                    .await
                    .expect("read HTTP header");
                assert!(bytes > 0, "{path}: connection closed before end of headers");
                if line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':') {
                    if name.eq_ignore_ascii_case("content-length") {
                        length = value.trim().parse::<usize>().ok();
                    }
                    if name.eq_ignore_ascii_case("content-type") {
                        content_type = Some(value.trim().to_owned());
                    }
                    if name.eq_ignore_ascii_case("x-conversion-status") {
                        assert!(conversion_status.replace(value.trim().to_owned()).is_none());
                    }
                }
            }
            let mut body = Vec::new();
            if method != "HEAD" {
                body.resize(length.expect("JSON response must have a content length"), 0);
                connection
                    .read_exact(&mut body)
                    .await
                    .expect("read HTTP body");
            }
            (code, content_type, body, conversion_status)
        })
        .await
        .unwrap_or_else(|error| panic!("{path}: {error}"));
        assert_eq!(
            code,
            Some(status),
            "{path}: {}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(content_type.as_deref(), Some("application/json"), "{path}");
        let value = if method == "HEAD" {
            Value::Null
        } else {
            serde_json::from_slice(&body).unwrap_or_else(|error| panic!("{path}: {error}"))
        };
        (value, conversion_status)
    }

    pub(super) async fn array(&mut self, path: &str) -> Vec<Value> {
        match self.request("GET", path, 200).await {
            Value::Array(units) => units,
            body => panic!("{path}: expected a bare array, got {body}"),
        }
    }

    pub(super) async fn data(&mut self, path: &str) -> Value {
        let body = self.request("GET", path, 200).await;
        response_data(path, body)
    }

    pub(super) async fn post_basic(
        &mut self,
        path: &str,
        payload: Value,
        expected_status: &str,
    ) -> Vec<Value> {
        let (body, status) = self
            .request_with_conversion_status("POST", path, 200, Some(&payload.to_string()))
            .await;
        assert_eq!(status.as_deref(), Some(expected_status), "{path}");
        match body {
            Value::Array(addresses) => addresses,
            other => panic!("{path}: expected a bare address array, got {other}"),
        }
    }

    pub(super) async fn error(&mut self, path: &str, status: u16, code: &str) -> Value {
        self.method_error("GET", path, status, code).await
    }

    pub(super) async fn method_error(
        &mut self,
        method: &str,
        path: &str,
        status: u16,
        code: &str,
    ) -> Value {
        let body = self.request(method, path, status).await;
        response_error(path, status, code, body)
    }

    pub(super) async fn post_error(
        &mut self,
        path: &str,
        payload: &str,
        status: u16,
        code: &str,
    ) -> Value {
        let body = self
            .request_with_json("POST", path, status, Some(payload))
            .await;
        response_error(path, status, code, body)
    }

    pub(super) async fn validation(&mut self, path: &str, field: &str) {
        let errors = self.error(path, 422, "VALIDATION_ERROR").await;
        super::unit_checks::assert_field_error(path, field, &errors);
    }
}

fn response_data(path: &str, mut body: Value) -> Value {
    assert_eq!(body.as_object().unwrap().len(), 4, "{path}: {body}");
    assert_eq!(body["success"], true, "{path}");
    assert_eq!(body["code"], "SUCCESS", "{path}");
    assert_eq!(body["message"], "Request succeeded", "{path}");
    body.as_object_mut()
        .unwrap()
        .remove("data")
        .expect("success response data")
}

fn response_error(path: &str, status: u16, code: &str, mut body: Value) -> Value {
    let field_errors = status == 422 && body["errors"].is_object();
    assert_eq!(
        body.as_object().unwrap().len(),
        3 + usize::from(field_errors),
        "{path}: {body}"
    );
    assert_eq!(body["success"], false, "{path}");
    assert_eq!(body["code"], code, "{path}: {body}");
    assert!(
        body["message"]
            .as_str()
            .is_some_and(|message| !message.is_empty()),
        "{path}: {body}"
    );
    assert!(body.get("data").is_none(), "{path}: {body}");
    body["errors"].take()
}
