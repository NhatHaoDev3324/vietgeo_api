use super::{Client, conversion, http, scenarios};
use crate::suite::harness::{API, Harness, WAIT};
use serde_json::{Value, json};
use std::{net::SocketAddr, path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
    task::JoinHandle,
    time::timeout,
};

pub(in crate::suite) struct Server {
    child: Child,
    drain: JoinHandle<()>,
    client: Client,
    statistics_path: PathBuf,
}

impl Server {
    pub(in crate::suite) async fn start(h: &Harness) -> Self {
        Self::start_with_config(h, 300, 0).await
    }

    pub(in crate::suite) async fn start_with_config(
        h: &Harness,
        ttl: u64,
        refresh_ms: u64,
    ) -> Self {
        let mut command = Command::from(h.command(API));
        command
            .kill_on_drop(true)
            .stderr(Stdio::piped())
            .env("LOG_CONSOLE_ENABLED", "true")
            .env("LOG_FILE_ENABLED", "false")
            .env("LOG_DIRECTORY", h.scratch.path().join("api-logs"))
            .env("LOG_LEVEL", "info")
            .env("ACCESS_LOG_ENABLED", "false")
            .env("RATE_LIMIT_ENABLED", "false")
            .env("CATALOG_CACHE_TTL_SECONDS", ttl.to_string())
            .env("CATALOG_REFRESH_INTERVAL_MS", refresh_ms.to_string());
        let mut child = command.spawn().expect("start HTTP application");
        let mut output = BufReader::new(child.stderr.take().unwrap());
        let address: SocketAddr = timeout(WAIT, async {
            let mut line = String::new();
            loop {
                line.clear();
                let bytes = output.read_line(&mut line).await.expect("read API log");
                assert!(bytes > 0, "API exited before listening");
                if line.contains("HTTP server listening") {
                    break line
                        .split_whitespace()
                        .find_map(|field| field.strip_prefix("address="))
                        .expect("startup address field")
                        .parse()
                        .expect("valid startup socket address");
                }
            }
        })
        .await
        .expect("API startup timeout");
        assert!(address.ip().is_loopback());
        let drain = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut output, &mut tokio::io::sink()).await;
        });
        Self {
            child,
            drain,
            client: Client::connect(address).await,
            statistics_path: h
                .scratch
                .path()
                .join("api-logs")
                .join("vietgeo-log-health.json"),
        }
    }

    pub(in crate::suite) async fn wait_for_import(&mut self) {
        timeout(Duration::from_secs(3), async {
            loop {
                if self.client.array("/api/v1").await.len() > 1 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("snapshot must refresh after import within the configured interval");
    }

    pub(in crate::suite) async fn check_snapshot_parity(&mut self, sql: &mut Self) {
        let cases = [
            ("/api/v1", 200),
            ("/api/v1?local=en", 200),
            ("/api/v1/p", 200),
            ("/api/v1/p?local=en", 200),
            ("/api/v1/d/01", 200),
            ("/api/v1/d/ha-noi", 200),
            ("/api/v1/w/001", 200),
            ("/api/v1/w/ba-dinh", 200),
            ("/api/v1/w/chau-thanh", 200),
            ("/api/v2/w/01", 200),
            ("/api/v2/w/ha-noi?local=en", 200),
            ("/api/v1/d/001/path", 200),
            ("/api/v1/w/00001/path?local=en", 200),
            ("/api/v2", 200),
            ("/api/v2?local=en", 200),
            ("/api/v2/p", 200),
            ("/api/v2/p?local=en", 200),
            ("/api/v2/w/00008/path?local=en", 200),
            ("/api/v1/p/01", 404),
            ("/api/v1/", 404),
            ("/api/v1/d/99", 404),
            ("/api/v1/d/khong-ton-tai", 404),
            ("/api/v2/p/01", 404),
            ("/api/v2/", 404),
            ("/api/v1/w/00001", 422),
            ("/api/v1/w/not_exists", 422),
            ("/api/v1/w/1", 422),
            ("/api/v2/w/00008", 422),
            ("/api/v2/w/tan-thanh", 404),
            ("/api/v1/d/001", 422),
            ("/api/v1/p/", 404),
            ("/api/v1/d/", 404),
            ("/api/v1/w/", 404),
            ("/api/v2/p/", 404),
            ("/api/v2/w/", 404),
            ("/api/v2/d/001", 404),
            ("/api/v1/p/?slug=AB", 404),
        ];
        for (path, expected) in cases {
            for method in ["GET", "HEAD"] {
                let snapshot = http::raw_request(self.client.address, method, path).await;
                let fallback = http::raw_request(sql.client.address, method, path).await;
                assert_eq!(snapshot, fallback, "{method} {path}: snapshot != SQL");
                assert_eq!(snapshot.0, expected, "{method} {path}");
            }
        }
    }

    pub(in crate::suite) async fn stop(mut self) {
        timeout(WAIT, self.child.kill()).await.unwrap().unwrap();
    }

    pub(in crate::suite) async fn check_empty(&mut self) {
        let client = &mut self.client;
        assert_eq!(
            client.data("/health").await,
            json!({"status": "ok", "version": env!("CARGO_PKG_VERSION")})
        );
        client.error("/ready", 503, "NOT_READY").await;
        for query in ["?local=en", ""] {
            for route in ["/api/v1", "/api/v1/p"] {
                let path = format!("{route}{query}");
                assert!(client.array(&path).await.is_empty(), "{path}");
            }
            for route in [
                "/api/v1/",
                "/api/v2/",
                "/api/v1/p/",
                "/api/v1/d/",
                "/api/v1/w/",
                "/api/v2/p/",
                "/api/v2/w/",
            ] {
                client
                    .error(&format!("{route}{query}"), 404, "NOT_FOUND")
                    .await;
            }
            for route in [
                "/api/v1/p/00",
                "/api/v2/p/00",
                "/api/v1/d/00",
                "/api/v1/w/000",
                "/api/v1/w/00000/path",
                "/api/v1/d/000/path",
            ] {
                client
                    .error(&format!("{route}{query}"), 404, "NOT_FOUND")
                    .await;
            }
            for route in [
                "/api/v2",
                "/api/v2/p",
                "/api/v2/w/00",
                "/api/v2/w/tan-thanh",
                "/api/v2/w/00008/path",
            ] {
                client
                    .error(&format!("{route}{query}"), 503, "DATASET_UNAVAILABLE")
                    .await;
            }
        }
        client.validation("/api/v2/p?local=fr", "local").await;
        client.error("/api/v2/p/?unknown=1", 404, "NOT_FOUND").await;
        conversion::check_unavailable(client).await;
    }

    pub(in crate::suite) async fn check_not_ready(&mut self) {
        self.client.error("/ready", 503, "NOT_READY").await;
        conversion::check_unavailable(&mut self.client).await;
    }

    pub(in crate::suite) async fn check_migrated_fixture(&mut self) {
        assert_eq!(self.client.data("/ready").await["status"], "ready");
        let legacy_ward = self.client.array("/api/v1/w/000").await;
        assert_eq!(legacy_ward.len(), 1);
        assert_eq!(legacy_ward[0]["code"], "00000");
        assert_eq!(legacy_ward[0]["slug"], "di-san");
        self.client.validation("/api/v1/w/00000", "code").await;
        for (route, first_code, label_en) in [
            ("/api/v1", "00", "Province"),
            ("/api/v2", "00", "Province"),
            ("/api/v1/p", "00", "Province"),
            ("/api/v2/p", "00", "Province"),
        ] {
            let default = self.client.array(route).await;
            assert_eq!(default[0]["code"], first_code, "{route}");
            let english = self.client.array(&format!("{route}?local=en")).await;
            assert_eq!(english[0]["code"], first_code, "{route}");
            assert_eq!(english[0]["type"], label_en, "{route}");
            if route == "/api/v2" {
                assert_eq!(
                    default[0]["wards"],
                    json!([{"code": "00000", "name": "Số Không", "full_name": "Xã Số Không", "type": "Xã", "slug": "so-khong"}])
                );
                assert_eq!(
                    default[1]["wards"],
                    json!([
                        {"code": "00008", "name": "Mẫu", "full_name": "Phường Mẫu", "type": "Phường", "slug": "mau"},
                        {"code": "20333", "name": "Mẫu", "full_name": "Đặc khu Mẫu", "type": "Đặc khu", "slug": "mau"}
                    ])
                );
                assert_eq!(
                    english[1]["wards"],
                    json!([
                        {"code": "00008", "name": "Mau", "full_name": "Mau Ward", "type": "Ward", "slug": "mau"},
                        {"code": "20333", "name": "Mau", "full_name": "Mau Special Zone", "type": "Special Zone", "slug": "mau"}
                    ])
                );
            }
            let vietnamese = format!("{route}?local=vn");
            assert_eq!(self.client.array(&vietnamese).await, default, "{route}");
            self.client.request("HEAD", &vietnamese, 200).await;
        }
        self.check_cache_statistics().await;
        conversion::check_fixture(&mut self.client).await;
    }

    async fn check_cache_statistics(&self) {
        timeout(WAIT, async {
            loop {
                if let Ok(bytes) = tokio::fs::read(&self.statistics_path).await {
                    let statistics: Value = serde_json::from_slice(&bytes).unwrap();
                    if statistics["pid"] == self.child.id().unwrap()
                        && statistics["cache"]["hits"] == 2
                        && statistics["cache"]["misses"] == 2
                    {
                        assert_eq!(statistics["cache"]["hit_rate_percent"], 50.0);
                        let slots = statistics["cache"]["slots"].as_array().unwrap();
                        assert_eq!(slots.len(), 2);
                        for slot in slots {
                            assert_eq!(slot["hits"], 1);
                            assert_eq!(slot["misses"], 1);
                        }
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("cache statistics should be published by the monitor");
    }

    pub(in crate::suite) async fn check_catalogs(
        &mut self,
        v1: &[Vec<Value>; 3],
        v2: &[Vec<Value>; 2],
    ) {
        let client = &mut self.client;
        assert_eq!(client.data("/").await, "VietGeo Api");
        assert_eq!(
            client.data("/ready").await,
            json!({"status": "ready", "version": env!("CARGO_PKG_VERSION")})
        );

        scenarios::check_trees(client, v1, v2).await;
        scenarios::check_locales(client).await;
        scenarios::check_paths(client, v1, v2).await;
        scenarios::check_children_slugs(client, v1).await;
        scenarios::check_children(client, v1, v2).await;
        scenarios::check_invalid_requests(client).await;
        conversion::check_catalogs(client, v1, v2).await;
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.drain.abort();
    }
}
