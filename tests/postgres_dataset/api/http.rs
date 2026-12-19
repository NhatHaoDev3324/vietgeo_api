use std::net::SocketAddr;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

use crate::suite::harness::WAIT;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct RawResponse(pub(super) u16, pub(super) Option<usize>, pub(super) Vec<u8>);

pub(super) async fn raw_request(address: SocketAddr, method: &str, path: &str) -> RawResponse {
    timeout(WAIT, async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.set_nodelay(true).unwrap();
        stream
            .write_all(
                format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .await
            .unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).await.unwrap();
        let split = response
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .expect("HTTP header terminator");
        let headers = String::from_utf8_lossy(&response[..split]);
        let status = headers
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse().ok())
            .expect("HTTP status");
        let content_length = headers.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse().ok())
                .flatten()
        });
        RawResponse(status, content_length, response.split_off(split + 4))
    })
    .await
    .unwrap_or_else(|error| panic!("{method} {path}: {error}"))
}
