use super::{A, A_SHA, API, B, Harness, WAIT};
use serde_json::{Value, json};
use std::{net::SocketAddr, process::Stdio};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    process::{Child, Command},
    task::JoinHandle,
    time::timeout,
};

struct Server {
    address: SocketAddr,
    _child: Child,
    drain: JoinHandle<()>,
    connection: BufReader<TcpStream>,
}

impl Server {
    async fn start(h: &Harness) -> Self {
        Self::configured(h, &[]).await
    }

    async fn configured(h: &Harness, settings: &[(&str, &str)]) -> Self {
        let mut command = Command::from(h.command(API));
        command
            .kill_on_drop(true)
            .stderr(Stdio::piped())
            .env("LOG_CONSOLE_ENABLED", "true")
            .env("LOG_FILE_ENABLED", "false")
            .env("LOG_LEVEL", "info")
            .env("ACCESS_LOG_ENABLED", "false")
            .env("REDIS_CACHE_ENABLED", "false")
            .env("RATE_LIMIT_ENABLED", "false")
            .envs(settings.iter().copied());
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
        let drain = tokio::spawn(async move {
            let _ = tokio::io::copy(&mut output, &mut tokio::io::sink()).await;
        });
        Self {
            address,
            _child: child,
            drain,
            connection: BufReader::new(TcpStream::connect(address).await.unwrap()),
        }
    }

    async fn request(&mut self, method: &str, path: &str, status: u16) -> Value {
        let request = format!("{method} {path} HTTP/1.1\r\nHost: {}\r\n\r\n", self.address);
        let connection = &mut self.connection;
        let (code, content_type, body) = timeout(WAIT, async {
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
            loop {
                line.clear();
                let bytes = connection
                    .read_line(&mut line)
                    .await
                    .expect("read HTTP header");
                assert!(bytes > 0, "connection closed before end of headers");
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
                }
            }
            let mut body = vec![0; length.expect("JSON response must have a content length")];
            connection
                .read_exact(&mut body)
                .await
                .expect("read HTTP body");
            (code, content_type, body)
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
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["success"], status == 200, "{path}: {json}");
        json
    }

    async fn get(&mut self, path: &str) -> Value {
        self.request("GET", &format!("/api/v1{path}"), 200).await["data"].take()
    }

    async fn error(&mut self, path: &str, status: u16, code: &str) -> Value {
        let body = self.request("GET", &format!("/api/v1{path}"), status).await;
        assert_eq!(body["code"], code, "{path}: {body}");
        assert!(body.get("data").is_none());
        body["errors"].clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.drain.abort();
    }
}

fn encode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

pub(super) async fn empty_registry(h: &Harness) {
    let mut server = Server::start(h).await;
    assert_eq!(
        server.request("GET", "/health", 200).await["data"]["status"],
        "ok"
    );
    assert_eq!(
        server.request("GET", "/ready", 503).await["code"],
        "NOT_READY"
    );
    let datasets = server.get("/datasets").await;
    assert_eq!(datasets["items"], json!([]));
    assert_eq!(
        datasets["pagination"],
        json!({"limit":20,"offset":0,"has_more":false})
    );
    server
        .error("/datasets/current", 503, "DATASET_UNAVAILABLE")
        .await;
    server
        .error("/administrative-units", 503, "DATASET_UNAVAILABLE")
        .await;
    server
        .error("/mappings?to_code=00008", 503, "DATASET_UNAVAILABLE")
        .await;
    drop(server);
}

pub(super) async fn published_snapshots(h: &Harness, db: &mut sqlx::PgConnection) {
    let mut server = Server::start(h).await;
    assert_eq!(
        server.request("GET", "/", 200).await,
        json!({"success":true,"code":"SUCCESS","message":"Request succeeded","data":"Hello Rust Backend!"})
    );
    assert_eq!(
        server.request("GET", "/ready", 200).await["data"]["status"],
        "ready"
    );
    check_units(&mut server).await;
    check_divisions_v2(&mut server).await;
    check_history(&mut server, db).await;
    check_datasets(&mut server).await;
    let response = server
        .request("POST", "/api/v1/administrative-units", 405)
        .await;
    assert_eq!(response["code"], "METHOD_NOT_ALLOWED");
    server.error("/not-an-endpoint", 404, "NOT_FOUND").await;
    drop(server);
    println!(
        "REST: 9 endpoints, stable pagination, filters, bidirectional claims and snapshot comparisons verified over HTTP"
    );
}

pub(super) struct CachedSnapshot {
    server: Server,
    redis: redis::aio::MultiplexedConnection,
    namespace: String,
}

impl CachedSnapshot {
    pub(super) async fn warm(h: &Harness, db: &mut sqlx::PgConnection) -> Option<Self> {
        let url = std::env::var("VIETGEO_TEST_REDIS_URL").ok()?;
        let parsed = url::Url::parse(&url).expect("invalid test Redis URL");
        assert!(
            parsed.scheme() == "redis" && parsed.host_str() == Some("127.0.0.1"),
            "test Redis must be loopback"
        );
        let namespace = format!("verify-{}", uuid::Uuid::new_v4().simple());
        let mut redis = redis::Client::open(url.as_str())
            .unwrap()
            .get_multiplexed_async_connection()
            .await
            .unwrap();
        let mut server = Server::configured(
            h,
            &[
                ("REDIS_CACHE_ENABLED", "true"),
                ("REDIS_URL", &url),
                ("REDIS_KEY_PREFIX", &namespace),
                ("REDIS_UNIT_TTL_SECONDS", "120"),
                ("HTTP_REQUEST_TIMEOUT_MS", "1000"),
            ],
        )
        .await;

        let path = "/administrative-units/00008";
        let expected = server.get(path).await;
        assert_eq!(expected["dataset_version"], A);
        assert_eq!(expected["profile"]["reported_population"], 93536);
        let keys: Vec<String> = redis::cmd("KEYS")
            .arg(format!("{namespace}:*"))
            .query_async(&mut redis)
            .await
            .unwrap();
        assert_eq!(keys.len(), 1);
        let ttl: i64 = redis::cmd("TTL")
            .arg(&keys[0])
            .query_async(&mut redis)
            .await
            .unwrap();
        assert!((1..=120).contains(&ttl));

        let legacy_path = "/legacy-units?code=00008";
        let mapping_path = "/mappings?to_code=00008";
        let legacy = server.get(legacy_path).await;
        let mappings = server.get(mapping_path).await;
        assert_eq!(legacy["items"][0]["name"], "Phường Liễu Giai");
        assert!(!mappings["items"].as_array().unwrap().is_empty());

        // Hot reads must return the same JSON even while fresh queries are blocked.
        sqlx::query("BEGIN").execute(&mut *db).await.unwrap();
        sqlx::query("LOCK TABLE administrative_units IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *db)
            .await
            .unwrap();
        assert_eq!(server.get(path).await, expected);
        assert_eq!(server.get(legacy_path).await, legacy);
        assert_eq!(server.get(mapping_path).await, mappings);
        server
            .error("/administrative-units/00025", 504, "REQUEST_TIMEOUT")
            .await;
        sqlx::query("ROLLBACK").execute(&mut *db).await.unwrap();
        assert_eq!(
            server.get("/administrative-units/00025").await["code"],
            "00025"
        );
        println!(
            "Redis: detail filled a TTL key; cached detail, legacy and mappings bypassed blocked PostgreSQL queries"
        );
        Some(Self {
            server,
            redis,
            namespace,
        })
    }

    pub(super) async fn after_publish(mut self, db: &mut sqlx::PgConnection) {
        let active = self.server.get("/administrative-units/00008").await;
        assert_eq!(active["dataset_version"], B);
        assert_eq!(active["profile"]["reported_population"], 93537);
        let old = self
            .server
            .get(&format!("/administrative-units/00008?dataset_version={A}"))
            .await;
        assert_eq!(old["dataset_version"], A);
        assert_eq!(old["profile"]["reported_population"], 93536);
        let keys: Vec<String> = redis::cmd("KEYS")
            .arg(format!("{}:*", self.namespace))
            .query_async(&mut self.redis)
            .await
            .unwrap();
        assert!(keys.iter().any(|key| key.contains(&format!(":{A}:unit:"))));
        assert!(keys.iter().any(|key| key.contains(&format!(":{B}:unit:"))));
        println!("Redis: running API switched to B immediately; pinned A remained readable");

        let base = format!("/datasets/versions/{B}/changes?from={A}&limit=1");
        let first = self.server.get(&base).await;
        assert_eq!(first["items"][0]["code"], "01");
        sqlx::query("BEGIN").execute(&mut *db).await.unwrap();
        sqlx::query("LOCK TABLE administrative_mappings IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *db)
            .await
            .unwrap();
        let last = self.server.get(&format!("{base}&offset=2")).await;
        assert_eq!(last["counts"], first["counts"]);
        assert_eq!(last["mapping_counts"], first["mapping_counts"]);
        assert_eq!(
            last["items"],
            json!([{"level":2,"code":"00008","kind":"changed"}])
        );
        assert_eq!(last["pagination"]["has_more"], false);
        sqlx::query("ROLLBACK").execute(&mut *db).await.unwrap();
        println!("Redis: a second comparison page reused the cached pair");
    }
}

async fn check_divisions_v2(server: &mut Server) {
    let tree = server.request("GET", "/api/v2/", 200).await;
    assert_eq!(tree["data"]["dataset_version"], B);
    let provinces = tree["data"]["provinces"].as_array().unwrap();
    let province_list = server.request("GET", "/api/v2/p/", 200).await;
    assert!(province_list["data"].get("pagination").is_none());
    let province_items = province_list["data"]["items"].as_array().unwrap();
    assert_eq!(provinces.len(), province_items.len());
    for (branch, province) in provinces.iter().zip(province_items) {
        assert_eq!(branch["code"], province["code"]);
        assert_eq!(branch["level"], 1);
        let wards = branch["wards"].as_array().unwrap();
        assert!(
            wards
                .windows(2)
                .all(|pair| pair[0]["code"].as_str() < pair[1]["code"].as_str())
        );
        assert!(
            wards
                .iter()
                .all(|ward| ward["level"] == 2 && ward["parent_code"] == branch["code"])
        );
    }
    let ward_list = server.request("GET", "/api/v2/w/", 200).await;
    assert!(ward_list["data"].get("pagination").is_none());
    let ward_items = ward_list["data"]["items"].as_array().unwrap();
    let mut expected: Vec<_> = provinces
        .iter()
        .flat_map(|province| province["wards"].as_array().unwrap())
        .collect();
    expected.sort_unstable_by_key(|ward| ward["code"].as_str().unwrap());
    assert_eq!(ward_items.iter().collect::<Vec<_>>(), expected);
    let province = server.request("GET", "/api/v2/p/01", 200).await;
    assert_eq!(province["data"]["profile"]["reported_ward_count"], 125);
    let wards = server
        .request("GET", "/api/v2/w/?parent_code=01", 200)
        .await;
    assert_eq!(wards["data"]["items"], provinces[0]["wards"]);
    let ward = server.request("GET", "/api/v2/w/00008", 200).await;
    assert_eq!(ward["data"]["parent_code"], "01");
    assert_eq!(ward["data"]["profile"]["area_km2"], "2.68");
    assert!(
        provinces[0]["wards"]
            .as_array()
            .unwrap()
            .iter()
            .any(|unit| unit["code"] == "00008")
    );

    for (path, status, code) in [
        ("/api/v2/p/00008", 422, "VALIDATION_ERROR"),
        ("/api/v2/w/01", 422, "VALIDATION_ERROR"),
        ("/api/v2/w/abcde", 422, "VALIDATION_ERROR"),
        ("/api/v2/p/99", 404, "NOT_FOUND"),
        ("/api/v2/w/00004", 404, "NOT_FOUND"),
        ("/api/v2/w/?limit=1", 400, "BAD_REQUEST"),
        ("/api/v2/p/?offset=1", 400, "BAD_REQUEST"),
        ("/api/v2/p/?level=2", 422, "VALIDATION_ERROR"),
        ("/api/v2/?limit=1", 400, "BAD_REQUEST"),
        ("/api/v2/?dataset_version=unknown", 404, "NOT_FOUND"),
    ] {
        assert_eq!(server.request("GET", path, status).await["code"], code);
    }
    let historic = server
        .request("GET", &format!("/api/v2/?dataset_version={A}"), 200)
        .await;
    assert_eq!(historic["data"]["dataset_version"], A);
}

async fn check_units(server: &mut Server) {
    let first = server.get("/administrative-units?level=1&limit=2").await;
    assert_eq!(first["dataset_version"], B);
    assert_eq!(first["items"][0]["code"], "01");
    assert_eq!(first["items"][1]["code"], "04");
    assert_eq!(
        first["pagination"],
        json!({"limit":2,"offset":0,"has_more":true})
    );
    let next = server
        .get("/administrative-units?level=1&limit=2&offset=2")
        .await;
    assert_eq!(next["items"][0]["code"], "08");
    let filtered = server
        .get("/administrative-units?type=central_city&q=01")
        .await;
    assert_eq!(filtered["items"].as_array().unwrap().len(), 1);
    assert_eq!(filtered["items"][0]["name"], "Hà Nội");
    assert_eq!(filtered["items"][0]["type"], "central_city");
    assert!(filtered["items"][0].get("id").is_none());
    let upper = server
        .get(&format!(
            "/administrative-units?level=1&q={}&sort=name",
            encode("ĐÀ NẴNG")
        ))
        .await;
    assert_eq!(upper["items"][0]["name"], "Đà Nẵng");
    let literal = server.get("/administrative-units?q=%25").await;
    assert_eq!(literal["items"], json!([]));
    let incompatible = server.get("/administrative-units?level=1&type=ward").await;
    assert_eq!(incompatible["items"], json!([]));
    let wards = server
        .get("/administrative-units?parent_code=01&limit=1")
        .await;
    assert_eq!(wards["items"][0]["parent_code"], "01");
    assert_eq!(
        server.get("/administrative-units?parent_code=99").await["items"],
        json!([])
    );

    let parent = server.get("/administrative-units/01").await;
    assert_eq!(parent["profile"]["reported_ward_count"], 125);
    assert_eq!(parent["parent_code"], Value::Null);
    let child = server.get("/administrative-units/00008").await;
    assert!(child.get("source_url").is_none());
    assert_eq!(child["parent_code"], "01");
    assert_eq!(child["profile"]["area_km2"], "2.68");
    assert_eq!(child["profile"]["reported_population"], 93537);
    assert!(
        child["profile"]["source_citation"]
            .as_str()
            .unwrap()
            .contains("1656")
    );
    let historic = server
        .get(&format!("/administrative-units/00008?dataset_version={A}"))
        .await;
    assert_eq!(historic["dataset_version"], A);
    assert_eq!(historic["profile"]["reported_population"], 93536);
    let missing_pop = server.get("/administrative-units/20333").await;
    assert_eq!(missing_pop["type"], "special_zone");
    assert_eq!(missing_pop["profile"]["reported_population"], Value::Null);

    let children = server
        .get("/administrative-units/01/children?type=ward&limit=2")
        .await;
    assert_eq!(children["items"][0]["code"], "00008");
    assert!(
        children["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|unit| unit["parent_code"] == "01" && unit["type"] == "ward")
    );
    assert_eq!(
        server.get("/administrative-units/00008/children").await["items"],
        json!([])
    );
    server
        .error("/administrative-units/00004", 404, "NOT_FOUND")
        .await;
    server
        .error("/administrative-units/99/children", 404, "NOT_FOUND")
        .await;
    server
        .error(
            "/administrative-units?dataset_version=not-published",
            404,
            "NOT_FOUND",
        )
        .await;
    server
        .error(
            "/administrative-units?limit=not-a-number",
            400,
            "BAD_REQUEST",
        )
        .await;
    server
        .error("/administrative-units?limit=1&limit=2", 400, "BAD_REQUEST")
        .await;
    server
        .error("/administrative-units?unknown=1", 400, "BAD_REQUEST")
        .await;
    for (path, field) in [
        ("/administrative-units/8", "code"),
        ("/administrative-units?limit=101", "limit"),
        ("/administrative-units?level=3", "level"),
        ("/administrative-units?type=fictional", "type"),
        ("/administrative-units?parent_code=00008", "parent_code"),
        ("/administrative-units?q=123", "q"),
    ] {
        assert!(
            server
                .error(path, 422, "VALIDATION_ERROR")
                .await
                .get(field)
                .is_some(),
            "{path}"
        );
    }
}

async fn check_history(server: &mut Server, db: &mut sqlx::PgConnection) {
    let old = server
        .get(&format!(
            "/legacy-units?code=00008&q={}",
            encode("LIỄU GIAI")
        ))
        .await;
    assert_eq!(old["items"][0]["name"], "Phường Liễu Giai");
    assert_eq!(old["items"][0]["district_name"], "Quận Ba Đình");
    assert_eq!(
        server.get("/legacy-units?code=99999").await["items"],
        json!([])
    );
    let split = server.get("/mappings?from_code=00007&limit=1").await;
    assert_eq!(split["dataset_version"], B);
    assert_eq!(split["items"][0]["from"]["code"], "00007");
    assert_eq!(split["items"][0]["to"]["code"], "00025");
    assert_eq!(split["pagination"]["has_more"], true);
    let other = server
        .get("/mappings?from_code=00007&limit=1&offset=1")
        .await;
    assert_eq!(other["items"][0]["to"]["code"], "00008");
    assert_eq!(other["pagination"]["has_more"], false);
    let reverse = server.get("/mappings?to_code=00008").await;
    let origins = reverse["items"].as_array().unwrap();
    assert!(origins.iter().any(|edge| edge["from"]["code"] == "00007"));
    assert!(
        origins
            .iter()
            .any(|edge| edge["from"]["name"] == "Phường Liễu Giai"
                && edge["to"]["name"] == "Phường Ngọc Hà")
    );
    let intersect = server.get("/mappings?from_code=00007&to_code=00008").await;
    assert_eq!(intersect["items"].as_array().unwrap().len(), 1);
    let (target, label): (String, String) = sqlx::query_as(
        "SELECT u.code, m.unresolved_name FROM administrative_mappings m
         JOIN administrative_units u ON u.id = m.to_unit_id JOIN dataset_state s ON s.active_dataset_version_id = m.dataset_version_id
         WHERE m.from_unit_id IS NULL AND m.source_until_on = '2026-04-30' ORDER BY m.source_row_number LIMIT 1"
    ).fetch_one(db).await.unwrap();
    let unresolved = server
        .get(&format!("/mappings?to_code={target}&limit=100"))
        .await;
    assert!(unresolved["items"].as_array().unwrap().iter().any(
        |edge| edge["from"]["code"].is_null()
            && edge["from"]["name"] == label
            && edge["source_until_on"] == "2026-04-30"
    ));
    assert_eq!(
        server.get("/mappings?to_code=99999").await["items"],
        json!([])
    );
    server.error("/mappings", 422, "VALIDATION_ERROR").await;
    server
        .error("/mappings?from_code=1", 422, "VALIDATION_ERROR")
        .await;
}

async fn check_datasets(server: &mut Server) {
    let current = server.get("/datasets/current").await;
    assert_eq!(current["version"], B);
    assert_eq!(current["active"], true);
    assert_eq!(current["format_version"], "4");
    for field in [
        "source_repository_url",
        "source_url",
        "license",
        "attribution",
    ] {
        assert!(current.get(field).is_none(), "obsolete field {field}");
    }
    assert_eq!(current["built_on"], "2026-11-02");
    assert_eq!(current["law_coverage_through"], "2026-09-20");
    assert_eq!(current["effective_on"], Value::Null);
    assert!(current["imported_at"].as_str().unwrap().ends_with('Z'));
    assert!(current.get("id").is_none());
    let first = server.get("/datasets?limit=1").await;
    assert_eq!(first["items"][0]["version"], B);
    assert_eq!(first["pagination"]["has_more"], true);
    let second = server.get("/datasets?limit=1&offset=1").await;
    assert_eq!(second["items"][0]["version"], A);
    assert_eq!(second["pagination"]["has_more"], false);
    let dated = server.get(&format!("/datasets/versions/{A}")).await;
    assert_eq!(dated["sha256"], A_SHA);
    assert_eq!(dated["active"], false);
    let base = format!("/datasets/versions/{B}/changes?from={A}");
    let changes = server.get(&format!("{base}&limit=2")).await;
    assert_eq!(changes["from"], A);
    assert_eq!(changes["to"], B);
    assert_eq!(
        changes["counts"],
        json!({"added":0,"changed":2,"absent":1,"unchanged":3352})
    );
    assert_eq!(changes["mapping_counts"], json!({"added":0,"absent":10}));
    assert_eq!(
        changes["items"],
        json!([{"level":1,"code":"01","kind":"changed"},{"level":2,"code":"00004","kind":"absent"}])
    );
    assert_eq!(changes["pagination"]["has_more"], true);
    let last = server.get(&format!("{base}&limit=2&offset=2")).await;
    assert_eq!(
        last["items"],
        json!([{"level":2,"code":"00008","kind":"changed"}])
    );
    assert_eq!(last["pagination"]["has_more"], false);
    let beyond = server.get(&format!("{base}&offset=4294967295")).await;
    assert_eq!(beyond["counts"], changes["counts"]);
    assert_eq!(beyond["items"], json!([]));
    assert_eq!(beyond["pagination"]["has_more"], false);

    let reverse = server
        .get(&format!("/datasets/versions/{A}/changes?from={B}"))
        .await;
    assert_eq!(
        reverse["counts"],
        json!({"added":1,"changed":2,"absent":0,"unchanged":3352})
    );
    assert_eq!(reverse["mapping_counts"], json!({"added":10,"absent":0}));
    assert_eq!(
        reverse["items"],
        json!([
            {"level":1,"code":"01","kind":"changed"},
            {"level":2,"code":"00004","kind":"added"},
            {"level":2,"code":"00008","kind":"changed"}
        ])
    );

    let same = server
        .get(&format!("/datasets/versions/{A}/changes?from={A}"))
        .await;
    assert_eq!(same["counts"]["unchanged"], 3355);
    assert_eq!(same["items"], json!([]));
    server
        .error("/datasets/versions/unknown", 404, "NOT_FOUND")
        .await;
    server
        .error(
            &format!("/datasets/versions/{B}/changes?from=unknown"),
            404,
            "NOT_FOUND",
        )
        .await;
    server
        .error(
            &format!("/datasets/versions/{B}/changes"),
            400,
            "BAD_REQUEST",
        )
        .await;
    server
        .error("/datasets/versions/none", 422, "VALIDATION_ERROR")
        .await;
}
