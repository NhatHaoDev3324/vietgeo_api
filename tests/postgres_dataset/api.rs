use super::{A, API, B, Harness, WAIT};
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
            .env("ACTIVE_SNAPSHOT_TTL_MS", "0")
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
        self.request("GET", path, 200).await["data"].take()
    }

    async fn error(&mut self, path: &str, status: u16, code: &str) -> Value {
        let mut body = self.request("GET", path, status).await;
        assert_eq!(body["code"], code, "{path}: {body}");
        assert!(body.get("data").is_none());
        body["errors"].take()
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
    assert_eq!(server.get("/health").await["status"], "ok");
    server.error("/ready", 503, "NOT_READY").await;
    assert_eq!(server.get("/api/v1/").await, json!({"provinces": []}));
    for path in [
        "/api/v2/",
        "/api/v2/p/",
        "/api/v2/p/01",
        "/api/v2/w/",
        "/api/v2/w/00008",
    ] {
        server.error(path, 503, "DATASET_UNAVAILABLE").await;
    }
}

pub(super) async fn published_snapshots(h: &Harness) {
    let mut server = Server::start(h).await;
    assert_eq!(server.get("/").await, "Hello Rust Backend!");
    assert_eq!(server.get("/ready").await["status"], "ready");
    check_v1(&mut server).await;
    check_v2(&mut server).await;
    check_invalid_requests(&mut server).await;
}

pub(super) async fn after_publish(h: &Harness) {
    let mut server = Server::start(h).await;
    let ward = server.get("/api/v2/w/00008").await;
    assert_eq!(ward["dataset_version"], B);
    assert_eq!(ward["profile"]["reported_population"], 93537);
    let province = server.get("/api/v2/p/01").await;
    assert_eq!(province["dataset_version"], B);
    assert_eq!(province["profile"]["reported_ward_count"], 125);
    let list = server.get("/api/v2/w/").await;
    assert_eq!(list["dataset_version"], B);
    assert_eq!(items(&list).len(), 3320);
    server.error("/api/v2/w/00004", 404, "NOT_FOUND").await;

    assert_eq!(server.get("/api/v1/w/00004").await["name"], "Trúc Bạch");
    assert_eq!(server.get("/api/v1/w/00008").await["name"], "Liễu Giai");
}

fn items(data: &Value) -> &[Value] {
    assert!(data.get("pagination").is_none());
    data["items"].as_array().unwrap()
}

fn code(unit: &Value) -> &str {
    unit["code"].as_str().unwrap()
}

fn assert_code_order(units: &[Value]) {
    assert!(units.windows(2).all(|pair| code(&pair[0]) < code(&pair[1])));
}

fn assert_name_order(units: &[Value]) {
    let key = |unit: &Value| unit["name"].as_str().unwrap().to_lowercase();
    assert!(
        units
            .windows(2)
            .all(|pair| { (key(&pair[0]), code(&pair[0])) < (key(&pair[1]), code(&pair[1])) })
    );
}

fn assert_same_unit(branch: &Value, unit: &Value) {
    for field in ["level", "code", "name", "full_name", "type", "parent_code"] {
        assert_eq!(
            branch[field],
            unit[field],
            "unit {} field {field}",
            code(unit)
        );
    }
}

async fn check_v1(server: &mut Server) {
    let tree = server.get("/api/v1/").await;
    assert!(tree.get("dataset_version").is_none());
    let provinces = tree["provinces"].as_array().unwrap();
    let province_list = server.get("/api/v1/p/?level=1").await;
    let district_list = server.get("/api/v1/d/?level=1").await;
    let ward_list = server.get("/api/v1/w/?level=3").await;
    let (province_items, district_items, ward_items) = (
        items(&province_list),
        items(&district_list),
        items(&ward_list),
    );
    assert_eq!(provinces.len(), 63);
    assert_eq!(province_items.len(), 63);
    assert_eq!(district_items.len(), 696);
    assert_eq!(ward_items.len(), 10035);
    assert_code_order(provinces);

    let mut districts_from_tree = Vec::new();
    let mut wards_from_tree = Vec::new();
    for (province, listed) in provinces.iter().zip(province_items) {
        assert_same_unit(province, listed);
        assert_eq!(province["level"], 1);
        assert_eq!(province["parent_code"], Value::Null);
        let districts = province["districts"].as_array().unwrap();
        assert_code_order(districts);
        for district in districts {
            assert_eq!(district["level"], 2);
            assert_eq!(district["parent_code"], province["code"]);
            districts_from_tree.push(district);
            let wards = district["wards"].as_array().unwrap();
            assert_code_order(wards);
            assert!(
                wards
                    .iter()
                    .all(|ward| { ward["level"] == 3 && ward["parent_code"] == district["code"] })
            );
            wards_from_tree.extend(wards);
        }
    }
    districts_from_tree.sort_unstable_by(|left, right| code(left).cmp(code(right)));
    wards_from_tree.sort_unstable_by(|left, right| code(left).cmp(code(right)));
    assert_eq!(districts_from_tree.len(), district_items.len());
    for (district, listed) in districts_from_tree.into_iter().zip(district_items) {
        assert_same_unit(district, listed);
    }
    assert!(ward_items.iter().eq(wards_from_tree));

    assert_eq!(server.get("/api/v1/p/01").await, province_items[0]);
    assert_eq!(
        server.get("/api/v1/d/001").await,
        json!({"level":2,"code":"001","name":"Ba Đình","full_name":"Quận Ba Đình","type":"urban_district","parent_code":"01"})
    );
    let ward = server.get("/api/v1/w/00001").await;
    assert_eq!(
        ward,
        json!({"level":3,"code":"00001","name":"Phúc Xá","full_name":"Phường Phúc Xá","type":"ward","parent_code":"001"})
    );
    let hanoi = &provinces[0];
    assert_eq!(hanoi["code"], "01");
    let hanoi_districts = hanoi["districts"].as_array().unwrap();
    let by_district = server.get("/api/v1/w/?parent_code=001&level=1").await;
    assert_eq!(by_district["items"], hanoi_districts[0]["wards"]);
    let by_province = server.get("/api/v1/w/?parent_code=01").await;
    let mut all_hanoi_wards: Vec<_> = hanoi_districts
        .iter()
        .flat_map(|district| district["wards"].as_array().unwrap())
        .collect();
    all_hanoi_wards.sort_unstable_by(|left, right| code(left).cmp(code(right)));
    assert!(items(&by_province).iter().eq(all_hanoi_wards));
    assert!(items(&by_province).len() > items(&by_district).len());

    for (path, expected) in [
        ("/api/v1/p/?type=central_city&q=01", &province_items[0]),
        (
            "/api/v1/d/?level=2&type=urban_district&q=001",
            &district_items[0],
        ),
        ("/api/v1/w/?parent_code=01&type=ward&q=00001", &ward),
    ] {
        assert_eq!(
            items(&server.get(path).await),
            std::slice::from_ref(expected)
        );
    }
    let matching = server
        .get(&format!("/api/v1/d/?q={}", encode("QUẬN BA ĐÌNH")))
        .await;
    assert_eq!(items(&matching), &district_items[..1]);
    assert!(items(&server.get("/api/v1/d/?q=QUAN+BA+DINH").await).is_empty());
    assert!(items(&server.get("/api/v1/w/?parent_code=999").await).is_empty());
    assert!(items(&server.get("/api/v1/w/?parent_code=00").await).is_empty());

    let sorted = server.get("/api/v1/p/?sort=name").await;
    assert_eq!(items(&sorted).len(), 63);
    assert_name_order(items(&sorted));
}

async fn check_v2(server: &mut Server) {
    let tree = server.get("/api/v2/").await;
    assert_eq!(tree["dataset_version"], A);
    let provinces = tree["provinces"].as_array().unwrap();
    let province_list = server.get("/api/v2/p/?level=1").await;
    let ward_list = server.get("/api/v2/w/?level=2").await;
    assert_eq!(province_list["dataset_version"], A);
    assert_eq!(ward_list["dataset_version"], A);
    assert_eq!(provinces.len(), 34);
    assert_eq!(items(&province_list).len(), 34);
    assert_eq!(items(&ward_list).len(), 3321);
    assert_code_order(provinces);

    let mut wards_from_tree = Vec::new();
    for (province, listed) in provinces.iter().zip(items(&province_list)) {
        assert_same_unit(province, listed);
        assert_eq!(province["level"], 1);
        assert!(province.get("districts").is_none());
        let wards = province["wards"].as_array().unwrap();
        assert_code_order(wards);
        assert!(
            wards
                .iter()
                .all(|ward| { ward["level"] == 2 && ward["parent_code"] == province["code"] })
        );
        wards_from_tree.extend(wards);
    }
    wards_from_tree.sort_unstable_by(|left, right| code(left).cmp(code(right)));
    assert!(items(&ward_list).iter().eq(wards_from_tree));

    let province = server.get("/api/v2/p/01").await;
    assert_eq!(province["dataset_version"], A);
    assert_eq!(province["profile"]["reported_ward_count"], 126);
    assert_eq!(province["parent_code"], Value::Null);
    let wards = server.get("/api/v2/w/?parent_code=01").await;
    assert_eq!(wards["items"], provinces[0]["wards"]);
    let ward = server.get("/api/v2/w/00008").await;
    assert_eq!(ward["dataset_version"], A);
    assert_eq!(ward["name"], "Phường Ngọc Hà");
    assert_eq!(ward["full_name"], Value::Null);
    assert_eq!(ward["parent_code"], "01");
    assert_eq!(ward["profile"]["area_km2"], "2.68");
    assert_eq!(ward["profile"]["reported_population"], 93536);
    assert!(
        ward["profile"]["source_citation"]
            .as_str()
            .unwrap()
            .contains("1656")
    );
    let exact = server
        .get("/api/v2/w/?parent_code=01&type=ward&q=00008")
        .await;
    assert_eq!(items(&exact).len(), 1);
    assert_same_unit(&ward, &items(&exact)[0]);
    assert!(items(&server.get("/api/v2/w/?parent_code=04&q=00008").await).is_empty());
    let special = server.get("/api/v2/w/20333").await;
    assert_eq!(special["type"], "special_zone");
    assert_eq!(special["profile"]["reported_population"], Value::Null);

    let name = server
        .get(&format!("/api/v2/p/?q={}&sort=name", encode("ĐÀ NẴNG")))
        .await;
    assert_eq!(items(&name).len(), 1);
    assert_eq!(items(&name)[0]["name"], "Đà Nẵng");
    assert!(items(&server.get("/api/v2/p/?q=DA+NANG").await).is_empty());
    assert!(items(&server.get("/api/v2/p/?q=%25").await).is_empty());
    assert!(items(&server.get("/api/v2/w/?parent_code=99").await).is_empty());
    assert!(items(&server.get("/api/v2/p/?type=ward").await).is_empty());
    let sorted = server.get("/api/v2/p/?sort=name").await;
    assert_eq!(items(&sorted).len(), 34);
    assert_name_order(items(&sorted));
}

async fn check_invalid_requests(server: &mut Server) {
    for path in [
        "/api/v1/administrative-units",
        "/api/v1/administrative-units/01",
        "/api/v1/administrative-units/01/children",
        "/api/v1/legacy-units",
        "/api/v1/mappings",
        "/api/v1/datasets",
        "/api/v1/datasets/current",
        "/api/v1/datasets/versions/vietgeo-2026-11-02",
        "/api/v1/datasets/versions/vietgeo-2026-11-02/changes",
        "/api/v2/d/",
        "/api/v2/d/001",
        "/api/v1/p/99",
        "/api/v1/d/999",
        "/api/v1/w/00000",
        "/api/v2/p/99",
        "/api/v2/w/00000",
    ] {
        server.error(path, 404, "NOT_FOUND").await;
    }
    for path in [
        "/api/v1/?level=1",
        "/api/v1/p/01?q=01",
        "/api/v1/d/001?sort=code",
        "/api/v1/w/00001?parent_code=01",
        "/api/v1/p/?parent_code=01",
        "/api/v1/d/?parent_code=01",
        "/api/v1/w/?limit=1",
        "/api/v1/d/?offset=1",
        "/api/v1/d/?dataset_version=old",
        "/api/v1/w/?parent_code=001&parent_code=01",
        "/api/v2/?dataset_version=vietgeo-2026-11-02",
        "/api/v2/p/01?level=1",
        "/api/v2/w/00008?dataset_version=vietgeo-2026-11-02",
        "/api/v2/w/?dataset_version=vietgeo-2026-11-02",
        "/api/v2/p/?parent_code=01",
        "/api/v2/w/?limit=1",
        "/api/v2/p/?offset=1",
        "/api/v2/p/?unknown=1",
        "/api/v2/p/?level=one",
    ] {
        server.error(path, 400, "BAD_REQUEST").await;
    }
    for (path, field) in [
        ("/api/v1/p/001", "code"),
        ("/api/v1/d/01", "code"),
        ("/api/v1/d/00a", "code"),
        ("/api/v1/w/001", "code"),
        ("/api/v1/p/?level=2", "level"),
        ("/api/v1/d/?level=3", "level"),
        ("/api/v1/w/?level=2", "level"),
        ("/api/v1/w/?parent_code=00001", "parent_code"),
        ("/api/v1/w/?parent_code=00a", "parent_code"),
        ("/api/v1/w/?type=special_zone", "type"),
        ("/api/v1/d/?q=0001", "q"),
        ("/api/v1/d/?sort=rank", "sort"),
        ("/api/v2/p/00008", "code"),
        ("/api/v2/w/01", "code"),
        ("/api/v2/w/abcde", "code"),
        ("/api/v2/p/?level=2", "level"),
        ("/api/v2/w/?level=1", "level"),
        ("/api/v2/w/?parent_code=001", "parent_code"),
        ("/api/v2/w/?type=township", "type"),
        ("/api/v2/w/?q=001", "q"),
    ] {
        let errors = server.error(path, 422, "VALIDATION_ERROR").await;
        assert!(errors[field].is_array(), "{path}: {errors}");
    }
    let denied = server.request("POST", "/api/v1/p/", 405).await;
    assert_eq!(denied["code"], "METHOD_NOT_ALLOWED");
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
        let redis = redis::Client::open(url.as_str())
            .unwrap()
            .get_multiplexed_async_connection()
            .await
            .unwrap();
        let server = Server::configured(
            h,
            &[
                ("REDIS_CACHE_ENABLED", "true"),
                ("REDIS_URL", &url),
                ("REDIS_KEY_PREFIX", &namespace),
                ("REDIS_UNIT_TTL_SECONDS", "120"),
                ("REDIS_LIST_TTL_SECONDS", "120"),
                ("REDIS_LOOKUP_TTL_SECONDS", "120"),
                ("HTTP_REQUEST_TIMEOUT_MS", "1000"),
            ],
        )
        .await;
        let mut cache = Self {
            server,
            redis,
            namespace,
        };

        let detail = "/api/v2/w/00008";
        let list = "/api/v2/w/?parent_code=01";
        let lookup = "/api/v2/w/?q=00008";
        let expected_detail = cache.server.get(detail).await;
        let expected_list = cache.server.get(list).await;
        let expected_lookup = cache.server.get(lookup).await;
        assert_eq!(expected_detail["dataset_version"], A);
        assert_eq!(expected_detail["profile"]["reported_population"], 93536);
        assert_eq!(items(&expected_lookup).len(), 1);
        let keys = cache.keys().await;
        assert_eq!(keys.len(), 3);
        for key in &keys {
            let ttl: i64 = redis::cmd("TTL")
                .arg(key)
                .query_async(&mut cache.redis)
                .await
                .unwrap();
            assert!((1..=120).contains(&ttl));
        }

        // A hot read can complete while a cold read must wait for PostgreSQL.
        sqlx::query("BEGIN").execute(&mut *db).await.unwrap();
        sqlx::query("LOCK TABLE administrative_units IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *db)
            .await
            .unwrap();
        assert_eq!(cache.server.get(detail).await, expected_detail);
        assert_eq!(cache.server.get(list).await, expected_list);
        assert_eq!(cache.server.get(lookup).await, expected_lookup);
        cache
            .server
            .error("/api/v2/w/00025", 504, "REQUEST_TIMEOUT")
            .await;
        sqlx::query("ROLLBACK").execute(&mut *db).await.unwrap();
        assert_eq!(cache.server.get("/api/v2/w/00025").await["code"], "00025");
        Some(cache)
    }

    async fn keys(&mut self) -> Vec<String> {
        redis::cmd("KEYS")
            .arg(format!("{}:*", self.namespace))
            .query_async(&mut self.redis)
            .await
            .unwrap()
    }

    pub(super) async fn after_publish(mut self) {
        let active = self.server.get("/api/v2/w/00008").await;
        assert_eq!(active["dataset_version"], B);
        assert_eq!(active["profile"]["reported_population"], 93537);
        let keys = self.keys().await;
        assert!(keys.iter().any(|key| key.contains(&format!(":{A}:unit:"))));
        assert!(keys.iter().any(|key| key.contains(&format!(":{B}:unit:"))));
    }
}
