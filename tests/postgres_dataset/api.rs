use super::{API, Harness, WAIT};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    net::SocketAddr,
    path::PathBuf,
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    process::{Child, Command},
    task::JoinHandle,
    time::timeout,
};

#[path = "conversion.rs"]
mod conversion;

pub(super) struct Server {
    child: Child,
    drain: JoinHandle<()>,
    client: Client,
    statistics_path: PathBuf,
}

impl Server {
    pub(super) async fn start(h: &Harness) -> Self {
        let mut command = Command::from(h.command(API));
        command
            .kill_on_drop(true)
            .stderr(Stdio::piped())
            .env("LOG_CONSOLE_ENABLED", "true")
            .env("LOG_FILE_ENABLED", "false")
            .env("LOG_DIRECTORY", h.scratch.path().join("api-logs"))
            .env("LOG_LEVEL", "info")
            .env("ACCESS_LOG_ENABLED", "false")
            .env("RATE_LIMIT_ENABLED", "false");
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

    pub(super) async fn stop(mut self) {
        timeout(WAIT, self.child.kill()).await.unwrap().unwrap();
    }

    pub(super) async fn check_empty(&mut self) {
        let client = &mut self.client;
        assert_eq!(
            client.data("/health").await,
            json!({"status": "ok", "version": env!("CARGO_PKG_VERSION")})
        );
        client.error("/ready", 503, "NOT_READY").await;
        for query in ["?local=en", ""] {
            for route in ["/api/v1/", "/api/v1/p/", "/api/v1/d/", "/api/v1/w/"] {
                let path = format!("{route}{query}");
                assert!(client.array(&path).await.is_empty(), "{path}");
            }
            client
                .error(&format!("/api/v1/w/00000{query}"), 404, "NOT_FOUND")
                .await;
            for route in [
                "/api/v2/",
                "/api/v2/p/",
                "/api/v2/p/01",
                "/api/v2/w/",
                "/api/v2/w/00008",
            ] {
                client
                    .error(&format!("{route}{query}"), 503, "DATASET_UNAVAILABLE")
                    .await;
            }
        }
        client.validation("/api/v2/w/001", "code").await;
        client
            .validation("/api/v2/w/?parent_code=001", "parent_code")
            .await;
        client
            .error("/api/v2/p/?unknown=1", 400, "BAD_REQUEST")
            .await;
        conversion::check_unavailable(client).await;
    }

    pub(super) async fn check_not_ready(&mut self) {
        self.client.error("/ready", 503, "NOT_READY").await;
        conversion::check_unavailable(&mut self.client).await;
    }

    pub(super) async fn check_migrated_fixture(&mut self) {
        assert_eq!(self.client.data("/ready").await["status"], "ready");
        assert_eq!(
            self.client.array("/api/v2/w/00008").await,
            [
                json!({"code": "00008", "name": "Mẫu", "full_name": "Phường Mẫu", "type": "Phường", "slug": "mau"})
            ]
        );
        assert_eq!(
            self.client.array("/api/v2/w/00008?local=en").await,
            [
                json!({"code": "00008", "name": "Mau", "full_name": "Mau Ward", "type": "Ward", "slug": "mau"})
            ]
        );
        assert_eq!(
            self.client.array("/api/v2/w/00000").await,
            [
                json!({"code": "00000", "name": "Số Không", "full_name": "Xã Số Không", "type": "Xã", "slug": "so-khong"})
            ]
        );
        let legacy_ward = self.client.array("/api/v1/w/00000").await;
        assert_eq!(legacy_ward.len(), 1);
        assert_eq!(legacy_ward[0]["code"], "00000");
        assert_eq!(legacy_ward[0]["slug"], "di-san");
        for (route, first_code, label_en) in [
            ("/api/v1/", "00", "Province"),
            ("/api/v2/", "00", "Province"),
            ("/api/v1/w/", "00000", "Commune"),
            ("/api/v2/w/", "00000", "Commune"),
        ] {
            let default = self.client.array(route).await;
            assert_eq!(default[0]["code"], first_code, "{route}");
            let english = self.client.array(&format!("{route}?local=en")).await;
            assert_eq!(english[0]["code"], first_code, "{route}");
            assert_eq!(english[0]["type"], label_en, "{route}");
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
                        && statistics["cache"]["hits"] == 4
                        && statistics["cache"]["misses"] == 4
                    {
                        assert_eq!(statistics["cache"]["hit_rate_percent"], 50.0);
                        for slot in statistics["cache"]["slots"].as_array().unwrap() {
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

    pub(super) async fn check_catalogs(&mut self, v1: &[Vec<Value>; 3], v2: &[Vec<Value>; 2]) {
        let client = &mut self.client;
        assert_eq!(client.data("/").await, "VietGeo Api");
        assert_eq!(
            client.data("/ready").await,
            json!({"status": "ready", "version": env!("CARGO_PKG_VERSION")})
        );

        let routes = [
            ("/api/v1/p/", v1[0].as_slice()),
            ("/api/v1/d/", v1[1].as_slice()),
            ("/api/v1/w/", v1[2].as_slice()),
            ("/api/v2/p/", v2[0].as_slice()),
            ("/api/v2/w/", v2[1].as_slice()),
        ];
        for (path, source) in routes {
            let flat = client.array(path).await;
            assert_units(path, &flat, source, None);
        }
        check_trees(client, v1, v2).await;
        check_filters(client, v1, v2).await;
        check_locales(client).await;
        check_invalid_requests(client).await;
        conversion::check_catalogs(client, v1, v2).await;

        let address = client.address;
        let ((), (), (), ()) = tokio::join!(
            check_details(address, &routes, 0),
            check_details(address, &routes, 1),
            check_details(address, &routes, 2),
            check_details(address, &routes, 3),
        );
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.drain.abort();
    }
}

struct Client {
    address: SocketAddr,
    connection: BufReader<TcpStream>,
}

impl Client {
    async fn connect(address: SocketAddr) -> Self {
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

    async fn request(&mut self, method: &str, path: &str, status: u16) -> Value {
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

    async fn array(&mut self, path: &str) -> Vec<Value> {
        match self.request("GET", path, 200).await {
            Value::Array(units) => units,
            body => panic!("{path}: expected a bare array, got {body}"),
        }
    }

    async fn data(&mut self, path: &str) -> Value {
        let body = self.request("GET", path, 200).await;
        response_data(path, body)
    }

    async fn post_basic(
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

    async fn error(&mut self, path: &str, status: u16, code: &str) -> Value {
        self.method_error("GET", path, status, code).await
    }

    async fn method_error(&mut self, method: &str, path: &str, status: u16, code: &str) -> Value {
        let body = self.request(method, path, status).await;
        response_error(path, status, code, body)
    }

    async fn post_error(&mut self, path: &str, payload: &str, status: u16, code: &str) -> Value {
        let body = self
            .request_with_json("POST", path, status, Some(payload))
            .await;
        response_error(path, status, code, body)
    }

    async fn validation(&mut self, path: &str, field: &str) {
        let errors = self.error(path, 422, "VALIDATION_ERROR").await;
        assert_field_error(path, field, &errors);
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

fn assert_field_error(path: &str, field: &str, errors: &Value) {
    assert_eq!(errors.as_object().unwrap().len(), 1, "{path}: {errors}");
    let messages = errors[field]
        .as_array()
        .unwrap_or_else(|| panic!("{path}: {errors}"));
    assert!(
        !messages.is_empty() && messages.iter().all(Value::is_string),
        "{path}: {errors}"
    );
}

fn encode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

fn code(unit: &Value) -> &str {
    unit["code"].as_str().unwrap()
}

fn expected_slug(name: &str) -> String {
    use unicode_normalization::UnicodeNormalization;

    name.nfd()
        .map(|c| match c {
            'Đ' | 'đ' => 'd',
            _ => c.to_ascii_lowercase(),
        })
        .filter(|c| c.is_ascii_alphanumeric() || c.is_ascii_whitespace() || *c == '-')
        .collect::<String>()
        .split(|c: char| c.is_ascii_whitespace() || c == '-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn assert_unit(actual: &Value, expected: &Value, children: Option<&str>) {
    let code = code(expected);
    let object = actual.as_object().expect("unit must be an object");
    assert_eq!(
        object.len(),
        if children.is_some() { 6 } else { 5 },
        "unit {code}: {actual}"
    );
    for field in ["code", "name", "full_name"] {
        assert!(
            actual[field].is_string(),
            "unit {code} field {field}: {actual}"
        );
        assert_eq!(actual[field], expected[field], "unit {code} field {field}");
    }
    let label = match expected["type"].as_str().unwrap() {
        "province" => "Tỉnh",
        "central_city" | "provincial_city" | "municipal_city" => "Thành phố",
        "district" => "Huyện",
        "urban_district" => "Quận",
        "town" => "Thị xã",
        "commune" => "Xã",
        "ward" => "Phường",
        "township" => "Thị trấn",
        "special_zone" => "Đặc khu",
        key => panic!("unknown fixture type: {key}"),
    };
    assert_eq!(actual["type"], label, "unit {code} field type");
    assert_eq!(
        actual["slug"],
        expected_slug(expected["name"].as_str().unwrap()),
        "unit {code} field slug"
    );
    if let Some(key) = children {
        assert!(actual[key].is_array(), "unit {code}: expected {key} array");
    }
}

fn assert_units<'a>(
    path: &str,
    actual: &[Value],
    expected: impl IntoIterator<Item = &'a Value, IntoIter: ExactSizeIterator>,
    children: Option<&str>,
) {
    let expected = expected.into_iter();
    assert_eq!(actual.len(), expected.len(), "{path}: row count");
    for (actual, expected) in actual.iter().zip(expected) {
        assert_unit(actual, expected, children);
    }
}

fn by_parent(rows: &[Value]) -> BTreeMap<&str, Vec<&Value>> {
    let mut grouped = BTreeMap::<_, Vec<_>>::new();
    for row in rows {
        grouped
            .entry(row["parent_code"].as_str().unwrap())
            .or_default()
            .push(row);
    }
    grouped
}

async fn check_trees(client: &mut Client, v1: &[Vec<Value>; 3], v2: &[Vec<Value>; 2]) {
    let forest = client.array("/api/v1/").await;
    assert_units("/api/v1/", &forest, &v1[0], Some("districts"));
    let mut districts = by_parent(&v1[1]);
    let mut wards = by_parent(&v1[2]);
    for province in &forest {
        let branches = province["districts"].as_array().unwrap();
        assert_units(
            code(province),
            branches,
            districts.remove(code(province)).unwrap_or_default(),
            Some("wards"),
        );
        for district in branches {
            assert_units(
                code(district),
                district["wards"].as_array().unwrap(),
                wards.remove(code(district)).unwrap_or_default(),
                None,
            );
        }
    }
    assert!(
        districts.is_empty() && wards.is_empty(),
        "v1 source has unvisited children"
    );

    let forest = client.array("/api/v2/").await;
    assert_units("/api/v2/", &forest, &v2[0], Some("wards"));
    let mut wards = by_parent(&v2[1]);
    for province in &forest {
        assert_units(
            code(province),
            province["wards"].as_array().unwrap(),
            wards.remove(code(province)).unwrap_or_default(),
            None,
        );
    }
    assert!(wards.is_empty(), "v2 source has unvisited wards");
}

async fn check_details(address: SocketAddr, routes: &[(&str, &[Value])], lane: usize) {
    let mut client = Client::connect(address).await;
    for (route, rows) in routes {
        for expected in rows.iter().skip(lane).step_by(4) {
            let path = format!("{route}{}", code(expected));
            assert_units(&path, &client.array(&path).await, [expected], None);
        }
    }
}

fn find<'a>(rows: &'a [Value], target: &str) -> &'a Value {
    rows.iter().find(|unit| code(unit) == target).unwrap()
}

async fn check_filters(client: &mut Client, v1: &[Vec<Value>; 3], v2: &[Vec<Value>; 2]) {
    let district = find(&v1[1], "001");
    let ward = find(&v1[2], "00001");
    let hanoi_districts: BTreeSet<_> = v1[1]
        .iter()
        .filter(|row| row["parent_code"] == "01")
        .map(code)
        .collect();
    let hanoi_wards: Vec<_> = v1[2]
        .iter()
        .filter(|row| hanoi_districts.contains(row["parent_code"].as_str().unwrap()))
        .collect();
    let district_wards: Vec<_> = v1[2]
        .iter()
        .filter(|row| row["parent_code"] == "001")
        .collect();
    let current_wards: Vec<_> = v2[1]
        .iter()
        .filter(|row| row["parent_code"] == "01")
        .collect();
    let special_zones: Vec<_> = v2[1]
        .iter()
        .filter(|row| row["type"] == "special_zone")
        .collect();
    assert!(hanoi_wards.len() > district_wards.len());
    for (path, expected) in [
        ("/api/v1/w/?parent_code=001&level=1", district_wards),
        ("/api/v1/w/?parent_code=01&level=3&sort=code", hanoi_wards),
        ("/api/v2/w/?parent_code=01&level=2", current_wards),
        ("/api/v2/w/?type=special_zone", special_zones),
    ] {
        assert_units(path, &client.array(path).await, expected, None);
    }
    for (path, expected) in [
        ("/api/v1/d/?level=1", &v1[1]),
        ("/api/v1/w/?level=1", &v1[2]),
    ] {
        assert_units(path, &client.array(path).await, expected, None);
    }
    for (path, expected) in [
        (
            "/api/v1/p/?level=1&type=central_city&q=01",
            find(&v1[0], "01"),
        ),
        ("/api/v1/d/?level=2&type=urban_district&q=001", district),
        ("/api/v1/w/?parent_code=01&type=ward&q=00001", ward),
        (
            "/api/v2/p/?level=1&type=central_city&q=01",
            find(&v2[0], "01"),
        ),
        (
            "/api/v2/w/?parent_code=01&type=ward&q=%2000008+",
            find(&v2[1], "00008"),
        ),
        (
            "/api/v2/w/?type=special_zone&q=20333",
            find(&v2[1], "20333"),
        ),
    ] {
        assert_units(path, &client.array(path).await, [expected], None);
    }
    for (route, name, expected) in [
        ("/api/v1/d/", "QUẬN BA ĐÌNH", district),
        ("/api/v2/p/", "ĐÀ NẴNG", find(&v2[0], "48")),
        ("/api/v2/w/", "PHƯỜNG NGỌC HÀ", find(&v2[1], "00008")),
    ] {
        let path = format!("{route}?q={}&sort=name", encode(name));
        assert_units(&path, &client.array(&path).await, [expected], None);
    }
    for path in [
        "/api/v1/d/?q=QUAN+BA+DINH",
        "/api/v1/w/?parent_code=999",
        "/api/v1/w/?parent_code=00",
        "/api/v1/w/?type=commune&q=00001",
        "/api/v2/w/?parent_code=04&q=00008",
        "/api/v2/p/?q=DA+NANG",
        "/api/v2/p/?q=%25",
        "/api/v2/w/?parent_code=99",
        "/api/v2/p/?type=ward",
    ] {
        assert!(client.array(path).await.is_empty(), "{path}");
    }
    let max = format!("/api/v2/p/?q={}", encode(&"à".repeat(120)));
    assert!(client.array(&max).await.is_empty());

    for (path, all) in [
        ("/api/v1/p/?sort=name", &v1[0]),
        ("/api/v2/p/?sort=name", &v2[0]),
    ] {
        let mut ordered: Vec<_> = all.iter().collect();
        ordered.sort_by_cached_key(|&unit| {
            (unit["name"].as_str().unwrap().to_lowercase(), code(unit))
        });
        assert_units(path, &client.array(path).await, ordered, None);
    }
}

async fn check_locales(client: &mut Client) {
    let hanoi = json!({"code":"01", "name":"Ha Noi", "full_name":"Ha Noi City", "type":"Centrally Governed City", "slug":"ha-noi"});
    let ba_dinh = json!({"code":"001", "name":"Ba Dinh", "full_name":"Ba Dinh District", "type":"Urban District", "slug":"ba-dinh"});
    let phuc_xa = json!({"code":"00001", "name":"Phuc Xa", "full_name":"Phuc Xa Ward", "type":"Ward", "slug":"phuc-xa"});
    let ngoc_ha = json!({"code":"00008", "name":"Ngoc Ha", "full_name":"Ngoc Ha Ward", "type":"Ward", "slug":"ngoc-ha"});

    let historical = client.array("/api/v1/?local=en").await;
    let historical_hanoi = find(&historical, "01");
    let district = find(historical_hanoi["districts"].as_array().unwrap(), "001");
    let ward = find(district["wards"].as_array().unwrap(), "00001");
    let current = client.array("/api/v2/?local=en").await;
    let current_hanoi = find(&current, "01");
    let current_ward = find(current_hanoi["wards"].as_array().unwrap(), "00008");
    for (node, fields) in [
        (historical_hanoi, &hanoi),
        (district, &ba_dinh),
        (current_hanoi, &hanoi),
    ] {
        assert_eq!(node.as_object().unwrap().len(), 6, "unit {}", code(node));
        for (key, expected) in fields.as_object().unwrap() {
            assert_eq!(&node[key], expected, "unit {} field {key}", code(node));
        }
    }
    assert_eq!(ward, &phuc_xa);
    assert_eq!(current_ward, &ngoc_ha);

    let ho_chi_minh = json!({"code":"79", "name":"Ho Chi Minh", "full_name":"Ho Chi Minh City", "type":"Centrally Governed City", "slug":"ho-chi-minh"});
    let hoang_sa = json!({"code":"20333", "name":"Hoang Sa", "full_name":"Hoang Sa Special Zone", "type":"Special Zone", "slug":"hoang-sa"});
    let numbered_ward =
        json!({"code":"19333", "name":"1", "full_name":"Ward 1", "type":"Ward", "slug":"1"});
    for (path, expected) in [
        ("/api/v1/p/?local=en&q=01", &hanoi),
        ("/api/v1/p/01?local=en", &hanoi),
        (
            "/api/v1/d/?local=en&type=urban_district&q=BA+DINH+DISTRICT",
            &ba_dinh,
        ),
        ("/api/v1/d/001?local=en", &ba_dinh),
        (
            "/api/v1/w/?local=en&parent_code=001&type=ward&q=00001",
            &phuc_xa,
        ),
        ("/api/v1/w/00001?local=en", &phuc_xa),
        ("/api/v2/p/?local=en&q=ho+chi+minh+city", &ho_chi_minh),
        ("/api/v2/p/79?local=en", &ho_chi_minh),
        (
            "/api/v2/w/?local=en&parent_code=01&type=ward&q=NGOC+HA+WARD",
            &ngoc_ha,
        ),
        ("/api/v2/w/00008?local=en", &ngoc_ha),
        ("/api/v2/w/20333?local=en", &hoang_sa),
        ("/api/v1/w/19333?local=en", &numbered_ward),
    ] {
        assert_eq!(
            client.array(path).await.as_slice(),
            std::slice::from_ref(expected),
            "{path}"
        );
    }

    let default = client.array("/api/v1/w/00001").await;
    assert_eq!(
        default,
        [
            json!({"code":"00001", "name":"Phúc Xá", "full_name":"Phường Phúc Xá", "type":"Phường", "slug":"phuc-xa"})
        ]
    );
    assert_eq!(client.array("/api/v1/w/00001?local=vn").await, default);
    let vietnamese_city = client.array("/api/v2/p/79?local=vn").await;
    assert_eq!(find(&vietnamese_city, "79")["name"], "TP. Hồ Chí Minh");
    assert_eq!(find(&vietnamese_city, "79")["slug"], "tp-ho-chi-minh");

    for (locale, first, second) in [("en", "11", "01"), ("vn", "01", "11")] {
        let rows = client
            .array(&format!("/api/v2/p/?local={locale}&sort=name"))
            .await;
        let position = |target| rows.iter().position(|unit| code(unit) == target).unwrap();
        assert!(
            position(first) < position(second),
            "{locale}: {first} before {second}"
        );
    }
    for path in [
        "/api/v2/w/?local=en&parent_code=99",
        "/api/v2/p/?local=vn&q=DA+NANG",
    ] {
        assert!(client.array(path).await.is_empty(), "{path}");
    }
    client
        .error("/api/v2/w/00000?local=en", 404, "NOT_FOUND")
        .await;
}

async fn check_invalid_requests(client: &mut Client) {
    for route in [
        "/api/v1/",
        "/api/v1/w/",
        "/api/v1/w/00001",
        "/api/v2/",
        "/api/v2/w/",
        "/api/v2/w/00008",
    ] {
        for value in ["fr", "", "EN", "vi", "%20"] {
            let path = format!("{route}?local={value}");
            assert_eq!(
                client.error(&path, 422, "VALIDATION_ERROR").await,
                json!({"local": ["Use vn or en"]}),
                "{path}"
            );
        }
        for query in ["local=en&local=vn", "locale=en", "local=en&unknown=1"] {
            client
                .error(&format!("{route}?{query}"), 400, "BAD_REQUEST")
                .await;
        }
        client
            .request("HEAD", &format!("{route}?local=en"), 200)
            .await;
        client
            .request("HEAD", &format!("{route}?local=fr"), 422)
            .await;
    }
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
        client.error(path, 404, "NOT_FOUND").await;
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
        "/api/v2/?dataset_version=old",
        "/api/v2/p/01?level=1",
        "/api/v2/w/00008?dataset_version=old",
        "/api/v2/w/?dataset_version=old",
        "/api/v2/p/?parent_code=01",
        "/api/v2/w/?limit=1",
        "/api/v2/w/?offset=1",
        "/api/v2/p/?unknown=1",
        "/api/v2/p/?level=one",
    ] {
        client.error(path, 400, "BAD_REQUEST").await;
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
        ("/api/v1/w/?parent_code=00a&level=2", "parent_code"),
        ("/api/v1/w/?type=special_zone", "type"),
        ("/api/v1/w/?type=Ward&local=en", "type"),
        ("/api/v1/d/?q=0001", "q"),
        ("/api/v1/d/?sort=rank", "sort"),
        ("/api/v2/p/00008", "code"),
        ("/api/v2/w/01", "code"),
        ("/api/v2/w/abcde", "code"),
        ("/api/v2/p/?level=2", "level"),
        ("/api/v2/w/?level=1", "level"),
        ("/api/v2/w/?parent_code=001", "parent_code"),
        ("/api/v2/w/?type=township", "type"),
        ("/api/v2/w/?type=Ward&local=en", "type"),
        ("/api/v2/w/?q=001", "q"),
        ("/api/v2/w/?q=+", "q"),
        ("/api/v2/w/?q=a%09b", "q"),
    ] {
        client.validation(path, field).await;
    }
    let too_long = format!("/api/v2/p/?q={}", encode(&"à".repeat(121)));
    client.validation(&too_long, "q").await;
    client
        .method_error("POST", "/api/v1/p/", 405, "METHOD_NOT_ALLOWED")
        .await;
    client
        .method_error("POST", "/api/v2/w/00008", 405, "METHOD_NOT_ALLOWED")
        .await;
}
