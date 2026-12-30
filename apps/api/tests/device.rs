use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use connectrpc::{
    Protocol, Server,
    client::{ClientConfig, HttpClient},
};
use nasne_api::{Config, service};
use nasne_proto::nasne::v1::*;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    task::JoinHandle,
};

const TOKEN: &str = "synthetic-test-token-00000000000000";
const NAME: &str = include_str!("../../../tests/fixtures/status/box-name.json");
const STATUS: &str = include_str!("../../../tests/fixtures/status/box-status.json");
const HDDS: &str = include_str!("../../../tests/fixtures/status/hdd-list.json");
const INFO: &str = include_str!("../../../tests/fixtures/status/hdd-info.json");

struct Mock {
    origin: String,
    requests: Arc<Mutex<Vec<String>>>,
    task: JoinHandle<()>,
}

impl Mock {
    async fn start(replies: Vec<(u16, String, Duration)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let task = tokio::spawn(async move {
            for (status, body, delay) in replies {
                let (mut stream, _) = listener.accept().await.unwrap();
                let request = read_request(&mut stream).await;
                recorded.lock().unwrap().push(request);
                tokio::time::sleep(delay).await;
                let reply = format!(
                    "HTTP/1.1 {status} Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
            }
        });
        Self {
            origin,
            requests,
            task,
        }
    }

    async fn finish(&mut self, paths: &[&str]) {
        tokio::time::timeout(Duration::from_secs(3), &mut self.task)
            .await
            .unwrap()
            .unwrap();
        let expected: Vec<_> = paths
            .iter()
            .map(|path| format!("GET {path} HTTP/1.1"))
            .collect();
        assert_eq!(*self.requests.lock().unwrap(), expected);
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn read_request(stream: &mut tokio::net::TcpStream) -> String {
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        request.push(stream.read_u8().await.unwrap());
        assert!(request.len() < 8192);
    }
    String::from_utf8(request)
        .unwrap()
        .lines()
        .next()
        .unwrap()
        .into()
}

fn reply(body: &str) -> (u16, String, Duration) {
    (200, body.into(), Duration::ZERO)
}

struct Api {
    origin: String,
    task: JoinHandle<Result<(), Box<dyn std::error::Error + Send + Sync>>>,
}
impl Api {
    async fn start(origin: &str) -> Self {
        let server = Server::bind("127.0.0.1:0").await.unwrap();
        let address = server.local_addr().unwrap();
        let config = Config::new("synthetic", origin, TOKEN)
            .unwrap()
            .with_media_origin(origin)
            .unwrap();
        let task = tokio::spawn(server.serve_with_service(service(config)));
        Self {
            origin: format!("http://{address}"),
            task,
        }
    }

    fn client_config(&self) -> ClientConfig {
        ClientConfig::new(self.origin.parse().unwrap())
            .with_protocol(Protocol::Grpc)
            .with_default_timeout(Duration::from_secs(10))
            .with_default_header("authorization", format!("Bearer {TOKEN}"))
    }

    async fn connect(&self, method: &str, body: Value, auth: Option<&str>) -> (u16, Value) {
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut request = http
            .post(format!("{}/{method}", self.origin))
            .header("connect-protocol-version", "1")
            .timeout(Duration::from_secs(12))
            .json(&body);
        if let Some(auth) = auth {
            request = request.header("authorization", auth);
        }
        let response = request.send().await.unwrap();
        (response.status().as_u16(), response.json().await.unwrap())
    }

    async fn read(&self, method: &str, body: Value) -> (u16, Value) {
        self.connect(method, body, Some(&format!("Bearer {TOKEN}")))
            .await
    }
}
impl Drop for Api {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[tokio::test]
async fn guide_reads_allow_slow_epg_responses_beyond_the_old_sdk_and_rpc_deadlines() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let channels = json!({"errorcode":0,"channel":[
        {"networkId":102,"transportStreamId":12,"serviceId":101,"serviceType":1},
        {"networkId":102,"transportStreamId":12,"serviceId":102,"serviceType":1}
    ]})
    .to_string();
    let task = tokio::spawn(async move {
        let replies: [(&str, &[u8]); 4] = [
            (
                "GET /status/channelListGet?broadcastingType=2 HTTP/1.1",
                channels.as_bytes(),
            ),
            (
                "GET /status/EPGVersionInfoGet?broadcastingType=2 HTTP/1.1",
                include_bytes!("../../../tests/fixtures/programs/synthetic-version.bin"),
            ),
            (
                "GET /status/networkIfInfoGet HTTP/1.1",
                br#"{"errorcode":0,"macAddr":"02:00:00:12:34:56"}"#,
            ),
            (
                "POST /chEpg/EPGGet HTTP/1.1",
                include_bytes!("../../../tests/fixtures/programs/synthetic-guide.bin"),
            ),
        ];
        for (path, body) in replies {
            let (mut stream, _) = listener.accept().await.unwrap();
            assert_eq!(read_request(&mut stream).await, path);
            if path.starts_with("POST") {
                let mut request_body = [0; 56];
                stream.read_exact(&mut request_body).await.unwrap();
                tokio::time::sleep(Duration::from_secs(13)).await;
            }
            stream
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            stream.write_all(body).await.unwrap();
        }
    });
    let api = Api::start(&origin).await;
    let response = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!(
            "{}/nasne.v1.ProgramService/GetProgramGuide",
            api.origin
        ))
        .header("connect-protocol-version", "1")
        .bearer_auth(TOKEN)
        .timeout(Duration::from_secs(18))
        .json(&json!({"deviceId":"synthetic","broadcastingType":2,"startTime":"1","endTime":"2"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["channels"].as_array().unwrap().len(), 2);
    task.await.unwrap();
}

#[tokio::test]
async fn generated_grpc_clients_read_configuration_status_and_storage() {
    let mut mock = Mock::start(vec![reply(NAME), reply(STATUS), reply(HDDS), reply(INFO)]).await;
    let api = Api::start(&mock.origin).await;
    let device = DeviceServiceClient::new(HttpClient::plaintext_http2_only(), api.client_config());
    let storage =
        StorageServiceClient::new(HttpClient::plaintext_http2_only(), api.client_config());
    let devices = device
        .list_devices(ListDevicesRequest::default())
        .await
        .unwrap();
    assert_eq!(devices.view().devices.len(), 1);
    assert_eq!(devices.view().devices.first().unwrap().id, "synthetic");
    assert!(mock.requests.lock().unwrap().is_empty());
    let status = device
        .get_device_status(GetDeviceStatusRequest {
            device_id: "synthetic".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(status.view().name, "Synthetic nasne");
    let tuning = status.view().tuning_status.as_option().unwrap();
    assert_eq!(tuning.status, 987);
    assert_eq!(tuning.network_id, Some(1));
    assert_eq!(tuning.transport_stream_id, Some(2));
    assert_eq!(tuning.service_id, Some(3));
    let disks = storage
        .list_storage(ListStorageRequest {
            device_id: "synthetic".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(disks.view().storage.len(), 2);
    assert_eq!(disks.view().storage.first().unwrap().id, 0);
    assert_eq!(disks.view().storage.get(1).unwrap().mount_status, Some(987));
    let info = storage
        .get_storage_info(GetStorageInfoRequest {
            device_id: "synthetic".into(),
            storage_id: Some(7),
            ..Default::default()
        })
        .await
        .unwrap();
    let info = info.view().storage.as_option().unwrap();
    assert_eq!(info.id, 7);
    assert_eq!(info.name, Some("Synthetic HDD"));
    assert_eq!(info.total_bytes, Some(1_000_000_000_000));
    assert_eq!(info.used_bytes, Some(400_000_000_000));
    assert_eq!(info.free_bytes, Some(600_000_000_000));
    mock.finish(&[
        "/status/boxNameGet",
        "/status/boxStatusListGet",
        "/status/HDDListGet",
        "/status/HDDInfoGet?id=7",
    ])
    .await;
}

#[tokio::test]
async fn connect_preserves_absence_zero_and_full_integer_ranges() {
    let mut mock = Mock::start(vec![
        reply(NAME), reply(r#"{"errorcode":0}"#),
        reply(r#"{"errorcode":0,"number":0,"HDD":[]}"#),
        reply(r#"{"errorcode":0,"HDD":{"id":0,"usedVolumeSize":0,"freeVolumeSize":18446744073709551615}}"#),
        reply(NAME), reply(r#"{"errorcode":0,"tuningStatus":{"status":-9223372036854775808,"networkId":0}}"#),
    ]).await;
    let api = Api::start(&mock.origin).await;
    let (status, body) = api
        .read(
            "nasne.v1.DeviceService/GetDeviceStatus",
            json!({"deviceId":"synthetic"}),
        )
        .await;
    assert_eq!(status, 200);
    assert!(body.get("tuningStatus").is_none());
    let (status, body) = api
        .read(
            "nasne.v1.StorageService/ListStorage",
            json!({"deviceId":"synthetic"}),
        )
        .await;
    assert_eq!(status, 200);
    assert!(
        body.get("storage")
            .is_none_or(|value| value.as_array().unwrap().is_empty())
    );
    let (status, body) = api
        .read(
            "nasne.v1.StorageService/GetStorageInfo",
            json!({"deviceId":"synthetic","storageId":0}),
        )
        .await;
    assert_eq!(status, 200);
    assert!(body["storage"].get("totalBytes").is_none());
    assert!(body["storage"].get("name").is_none());
    assert_eq!(body["storage"]["usedBytes"], "0");
    assert_eq!(body["storage"]["freeBytes"], u64::MAX.to_string());
    let (status, body) = api
        .read(
            "nasne.v1.DeviceService/GetDeviceStatus",
            json!({"deviceId":"synthetic"}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(body["tuningStatus"]["status"], i64::MIN.to_string());
    assert_eq!(body["tuningStatus"]["networkId"], 0);
    assert!(body["tuningStatus"].get("serviceId").is_none());
    mock.finish(&[
        "/status/boxNameGet",
        "/status/boxStatusListGet",
        "/status/HDDListGet",
        "/status/HDDInfoGet?id=0",
        "/status/boxNameGet",
        "/status/boxStatusListGet",
    ])
    .await;
}

#[tokio::test]
async fn auth_and_validation_reject_before_any_device_request() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api::start(&format!("http://{}", listener.local_addr().unwrap())).await;
    for method in [
        "nasne.v1.DeviceService/ListDevices",
        "nasne.v1.DeviceService/GetDeviceStatus",
        "nasne.v1.StorageService/ListStorage",
        "nasne.v1.StorageService/GetStorageInfo",
    ] {
        for auth in [
            None,
            Some("Bearer incorrect"),
            Some("Bearer Synthetic-test-token-00000000000000"),
            Some("Bearer synthetic-test-token-00000000000001"),
            Some(TOKEN),
            Some("Basic invalid"),
        ] {
            let (status, body) = api.connect(method, json!({}), auth).await;
            assert_eq!(status, 401, "{method}: {body}");
            assert_eq!(body["code"], "unauthenticated");
            assert!(!body.to_string().contains(TOKEN));
        }
    }
    let client = DeviceServiceClient::new(
        HttpClient::plaintext_http2_only(),
        ClientConfig::new(api.origin.parse().unwrap()).with_protocol(Protocol::Grpc),
    );
    assert_eq!(
        client
            .list_devices(ListDevicesRequest::default())
            .await
            .unwrap_err()
            .code,
        connectrpc::ErrorCode::Unauthenticated
    );
    for id in [
        "",
        "http://127.0.0.1",
        "../synthetic",
        "日本語",
        &"a".repeat(65),
    ] {
        for method in [
            "nasne.v1.DeviceService/GetDeviceStatus",
            "nasne.v1.StorageService/ListStorage",
            "nasne.v1.StorageService/GetStorageInfo",
        ] {
            assert_eq!(
                api.read(
                    method,
                    if method.ends_with("GetStorageInfo") {
                        json!({"deviceId":id,"storageId":0})
                    } else {
                        json!({"deviceId":id})
                    }
                )
                .await
                .1["code"],
                "invalid_argument"
            );
        }
    }
    assert_eq!(
        api.read(
            "nasne.v1.DeviceService/GetDeviceStatus",
            json!({"deviceId":"other"})
        )
        .await
        .1["code"],
        "not_found"
    );
    for id in [Value::Null, json!(-1), json!(4294967296_u64), json!(1.5)] {
        assert_eq!(
            api.read(
                "nasne.v1.StorageService/GetStorageInfo",
                json!({"deviceId":"synthetic","storageId":id})
            )
            .await
            .1["code"],
            "invalid_argument"
        );
    }
    assert_eq!(
        api.read(
            "nasne.v1.StorageService/GetStorageInfo",
            json!({"deviceId":"synthetic"})
        )
        .await
        .1["code"],
        "invalid_argument"
    );
    assert_eq!(
        api.read("nasne.v1.DeviceService/Write", json!({})).await.1["code"],
        "permission_denied"
    );
    assert_eq!(
        api.read(
            "nasne.v1.StorageService/GetStorageInfo",
            json!({"deviceId":"a".repeat(17 * 1024),"storageId":0})
        )
        .await
        .1["code"],
        "resource_exhausted"
    );
    assert_eq!(
        api.read("nasne.v1.DeviceService/ListDevices", json!({}))
            .await
            .1["devices"][0]["id"],
        "synthetic"
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn device_failures_are_sanitized_and_recovery_is_not_cached() {
    let mut mock = Mock::start(vec![
        (503, "private upstream body".into(), Duration::ZERO),
        reply(r#"{"errorcode":987,"private":"secret"}"#),
        reply("private malformed response"),
        reply(r#"{"errorcode":0,"HDD":{"id":1}}"#),
        reply(&"x".repeat(nasne_sdk::MAX_RESPONSE_BYTES + 1)),
        reply(r#"{"errorcode":0,"HDD":{"id":0,"usedVolumeSize":0}}"#),
    ])
    .await;
    let api = Api::start(&mock.origin).await;
    for expected in [
        "unavailable",
        "failed_precondition",
        "data_loss",
        "data_loss",
        "resource_exhausted",
    ] {
        let (status, body) = api
            .read(
                "nasne.v1.StorageService/GetStorageInfo",
                json!({"deviceId":"synthetic","storageId":0}),
            )
            .await;
        assert_ne!(status, 200);
        assert_eq!(body["code"], expected);
        let error = body.to_string();
        for private in ["127.0.0.1", "private", "secret", "987", TOKEN] {
            assert!(!error.contains(private), "{error}");
        }
    }
    let (status, body) = api
        .read(
            "nasne.v1.StorageService/GetStorageInfo",
            json!({"deviceId":"synthetic","storageId":0}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(body["storage"]["usedBytes"], "0");
    mock.finish(&["/status/HDDInfoGet?id=0"; 6]).await;
    assert_eq!(
        api.read(
            "nasne.v1.StorageService/GetStorageInfo",
            json!({"deviceId":"synthetic","storageId":0})
        )
        .await
        .1["code"],
        "unavailable"
    );
}

#[tokio::test]
async fn sdk_timeout_maps_to_deadline_exceeded() {
    let mock = Mock::start(vec![(200, "{}".into(), Duration::from_secs(30))]).await;
    let api = Api::start(&mock.origin).await;
    let (status, body) = api
        .read(
            "nasne.v1.StorageService/ListStorage",
            json!({"deviceId":"synthetic"}),
        )
        .await;
    assert_eq!(status, 504);
    assert_eq!(body["code"], "deadline_exceeded");
    assert_eq!(mock.requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn rpc_deadline_cancels_device_work_and_releases_the_sdk_queue() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api::start(&format!("http://{}", listener.local_addr().unwrap())).await;
    let storage =
        StorageServiceClient::new(HttpClient::plaintext_http2_only(), api.client_config());
    let first = tokio::spawn(async move {
        storage
            .list_storage_with_options(
                ListStorageRequest {
                    device_id: "synthetic".into(),
                    ..Default::default()
                },
                connectrpc::client::CallOptions::default().with_timeout(Duration::from_millis(250)),
            )
            .await
            .unwrap_err()
            .code
    });
    let (mut stalled, _) = tokio::time::timeout(Duration::from_secs(2), listener.accept())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        read_request(&mut stalled).await,
        "GET /status/HDDListGet HTTP/1.1"
    );
    assert_eq!(
        first.await.unwrap(),
        connectrpc::ErrorCode::DeadlineExceeded
    );

    let storage =
        StorageServiceClient::new(HttpClient::plaintext_http2_only(), api.client_config());
    let next = tokio::spawn(async move {
        storage
            .list_storage(ListStorageRequest {
                device_id: "synthetic".into(),
                ..Default::default()
            })
            .await
            .unwrap()
    });
    // The first connection stays open without a response. The next request must
    // reach hardware before the first SDK operation's five-second timeout.
    let (mut stream, _) = tokio::time::timeout(Duration::from_secs(2), listener.accept())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        read_request(&mut stream).await,
        "GET /status/HDDListGet HTTP/1.1"
    );
    let body = r#"{"errorcode":0,"number":0,"HDD":[]}"#;
    stream
        .write_all(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), next)
            .await
            .unwrap()
            .unwrap()
            .view()
            .storage
            .len(),
        0
    );
    drop(stalled);
}

#[test]
fn configuration_fails_closed_without_echoing_secrets() {
    for id in ["", "a/b", "http://private", &"x".repeat(65)] {
        assert!(Config::new(id, "http://127.0.0.1:9", TOKEN).is_err());
    }
    for token in [
        "",
        "short",
        &"a".repeat(129),
        "secret\r\nheader-value-000000000000000000",
    ] {
        assert!(Config::new("synthetic", "http://127.0.0.1:9", token).is_err());
    }
    assert!(Config::new(&"a".repeat(64), "http://127.0.0.1:9", TOKEN).is_ok());
    for size in [32, 128] {
        assert!(Config::new("synthetic", "http://127.0.0.1:9", &"a".repeat(size)).is_ok());
    }
    assert_eq!(
        Config::new("synthetic", "http://user:private@127.0.0.1", TOKEN)
            .err()
            .unwrap(),
        "invalid device HTTP origin"
    );
}

#[tokio::test]
async fn response_limits_accept_the_boundary_and_reject_the_next_value() {
    let disk_list = |count| {
        json!({"errorcode":0,"number":count,"HDD":(0..count).map(|id| json!({"id":id})).collect::<Vec<_>>()}).to_string()
    };
    let name = |len| json!({"errorcode":0,"name":"é".repeat(len)}).to_string();
    let disk_name = |len| json!({"errorcode":0,"HDD":{"id":0,"name":"x".repeat(len)}}).to_string();
    let mut mock = Mock::start(vec![
        reply(&name(512)),
        reply(r#"{"errorcode":0}"#),
        reply(&name(513)),
        reply(&disk_list(64)),
        reply(&disk_list(65)),
        reply(&disk_name(1024)),
        reply(&disk_name(1025)),
    ])
    .await;
    let api = Api::start(&mock.origin).await;
    for method in [
        "nasne.v1.DeviceService/GetDeviceStatus",
        "nasne.v1.StorageService/ListStorage",
        "nasne.v1.StorageService/GetStorageInfo",
    ] {
        let input = if method.ends_with("GetStorageInfo") {
            json!({"deviceId":"synthetic","storageId":0})
        } else {
            json!({"deviceId":"synthetic"})
        };
        assert_eq!(api.read(method, input.clone()).await.0, 200);
        assert_eq!(
            api.read(method, input).await.1["code"],
            "resource_exhausted"
        );
    }
    mock.finish(&[
        "/status/boxNameGet",
        "/status/boxStatusListGet",
        "/status/boxNameGet",
        "/status/HDDListGet",
        "/status/HDDListGet",
        "/status/HDDInfoGet?id=0",
        "/status/HDDInfoGet?id=0",
    ])
    .await;
}

#[tokio::test]
async fn concurrent_device_requests_are_bounded_while_configuration_stays_available() {
    let mock = Mock::start(vec![(200, "{}".into(), Duration::from_secs(30))]).await;
    let api = Api::start(&mock.origin).await;
    let mut calls = tokio::task::JoinSet::new();
    for index in 0..5 {
        let device =
            DeviceServiceClient::new(HttpClient::plaintext_http2_only(), api.client_config());
        let client =
            StorageServiceClient::new(HttpClient::plaintext_http2_only(), api.client_config());
        calls.spawn(async move {
            if index % 2 == 0 {
                return device
                    .get_device_status(GetDeviceStatusRequest {
                        device_id: "synthetic".into(),
                        ..Default::default()
                    })
                    .await
                    .unwrap_err()
                    .code;
            }
            client
                .list_storage(ListStorageRequest {
                    device_id: "synthetic".into(),
                    ..Default::default()
                })
                .await
                .unwrap_err()
                .code
        });
    }
    let mut exhausted = 0;
    let mut expired = 0;
    while let Some(result) = calls.join_next().await {
        match result.unwrap() {
            connectrpc::ErrorCode::ResourceExhausted => exhausted += 1,
            connectrpc::ErrorCode::DeadlineExceeded => expired += 1,
            other => panic!("unexpected error: {other:?}"),
        }
        // This route does not wait for a permit or for hardware.
        assert_eq!(
            api.read("nasne.v1.DeviceService/ListDevices", json!({}))
                .await
                .0,
            200
        );
    }
    assert_eq!((exhausted, expired), (1, 4));
    assert_eq!(mock.requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn duplicate_credentials_and_oversized_requests_do_not_reach_hardware() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = Api::start(&format!("http://{}", listener.local_addr().unwrap())).await;
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let result: Value = http
        .post(format!("{}/nasne.v1.DeviceService/ListDevices", api.origin))
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("authorization", format!("Bearer {TOKEN}"))
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(result["code"], "unauthenticated");
    let (_, result) = api
        .read(
            "nasne.v1.DeviceService/GetDeviceStatus",
            json!({"deviceId":"x".repeat(17 * 1024)}),
        )
        .await;
    assert_eq!(result["code"], "resource_exhausted");
    let (_, result) = api
        .connect(
            "nasne.v1.DeviceService/ListDevices",
            json!({}),
            Some(&format!("bearer {TOKEN}")),
        )
        .await;
    assert_eq!(result["devices"][0]["id"], "synthetic");
    // Read RPCs are POST-only. GET must never initiate a device read.
    let response = http
        .get(format!(
            "{}/nasne.v1.StorageService/ListStorage?message=%7B%7D&encoding=json",
            api.origin
        ))
        .send()
        .await
        .unwrap();
    assert!(!response.status().is_success());
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
}

#[test]
fn binary_rejects_missing_or_invalid_configuration_before_listening() {
    for (id, origin, token) in [
        (None, None, None),
        (
            Some("synthetic"),
            Some("http://user:private@127.0.0.1"),
            Some(TOKEN),
        ),
        (
            Some("synthetic"),
            Some("http://127.0.0.1:9"),
            Some("private-invalid-token"),
        ),
    ] {
        let mut process = std::process::Command::new(env!("CARGO_BIN_EXE_nasne-api"));
        for (name, value) in [
            ("NASNE_DEVICE_ID", id),
            ("NASNE_ORIGIN", origin),
            ("NASNE_API_TOKEN", token),
        ] {
            process.env_remove(name);
            if let Some(value) = value {
                process.env(name, value);
            }
        }
        let output = process.output().unwrap();
        assert!(!output.status.success());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(!stderr.contains("private"));
        assert!(!stderr.contains("listening"));
        assert!(output.stdout.is_empty());
    }
}

#[tokio::test]
async fn status_fails_as_a_whole_and_recovers_after_either_read_fails() {
    let mut mock = Mock::start(vec![
        (503, "private".into(), Duration::ZERO),
        reply(NAME),
        reply(r#"{"errorcode":987}"#),
        reply(NAME),
        reply(STATUS),
    ])
    .await;
    let api = Api::start(&mock.origin).await;
    for code in ["unavailable", "failed_precondition"] {
        let (status, body) = api
            .read(
                "nasne.v1.DeviceService/GetDeviceStatus",
                json!({"deviceId":"synthetic"}),
            )
            .await;
        assert_ne!(status, 200);
        assert_eq!(body["code"], code);
        assert!(body.get("name").is_none());
        assert!(!body.to_string().contains("private"));
    }
    let (status, body) = api
        .read(
            "nasne.v1.DeviceService/GetDeviceStatus",
            json!({"deviceId":"synthetic"}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(body["name"], "Synthetic nasne");
    mock.finish(&[
        "/status/boxNameGet",
        "/status/boxNameGet",
        "/status/boxStatusListGet",
        "/status/boxNameGet",
        "/status/boxStatusListGet",
    ])
    .await;
}

#[tokio::test]
async fn program_service_preserves_pages_ids_and_optional_values_over_grpc_and_connect() {
    let recording = r#"{"errorcode":0,"totalMatches":3,"numberReturned":1,"item":[{"id":"18446744073709551615","title":"Synthetic recording","startDateTime":"20261219003000","duration":0,"storageId":0}]}"#;
    let reservation = r#"{"errorcode":0,"totalMatches":1,"numberReturned":1,"item":[{"id":"9007199254740993","title":"Synthetic reservation","conflictId":987}]}"#;
    let channels = r#"{"errorcode":0,"channel":[{"networkId":0,"transportStreamId":1,"serviceId":2,"serviceName":"Synthetic channel"}]}"#;
    let mut mock = Mock::start(vec![reply(recording), reply(reservation), reply(channels)]).await;
    let api = Api::start(&mock.origin).await;
    let client = ProgramServiceClient::new(HttpClient::plaintext_http2_only(), api.client_config());
    let response = client
        .list_recordings(ListRecordingsRequest {
            device_id: "synthetic".into(),
            offset: 1,
            page_size: 1,
            ..Default::default()
        })
        .await
        .unwrap();
    let page = response.view();
    assert_eq!(page.total_count, 3);
    assert_eq!(page.next_offset, Some(2));
    let item = page.recordings.first().unwrap();
    assert_eq!(item.id, "18446744073709551615");
    assert_eq!(item.duration_seconds, Some(0));
    assert_eq!(item.storage_id, Some(0));
    assert!(item.channel_name.is_none());
    assert!(item.start_time.is_some());
    let (_, page) = api
        .read(
            "nasne.v1.ProgramService/ListReservations",
            json!({"deviceId":"synthetic"}),
        )
        .await;
    assert_eq!(page["reservations"][0]["id"], "9007199254740993");
    assert_eq!(page["reservations"][0]["conflictId"], "987");
    assert!(page["reservations"][0].get("startTime").is_none());
    let (_, page) = api
        .read(
            "nasne.v1.ProgramService/ListChannels",
            json!({"deviceId":"synthetic","broadcastingType":2}),
        )
        .await;
    assert_eq!(page["channels"][0]["name"], "Synthetic channel");
    mock.finish(&[
        "/recorded/titleListGet?searchCriteria=0&filter=0&sortCriteria=0&startingIndex=1&requestedCount=1&withDescriptionLong=1&withUserData=0",
        "/schedule/reservedListGet?searchCriteria=0&filter=0&sortCriteria=0&startingIndex=0&requestedCount=32&withDescriptionLong=1&withUserData=0",
        "/status/channelListGet?broadcastingType=2"
    ]).await;
}

#[tokio::test]
async fn program_service_rejects_invalid_pages_windows_types_and_writes_before_device_access() {
    let mock = Mock::start(vec![]).await;
    let api = Api::start(&mock.origin).await;
    for method in [
        "ListRecordings",
        "ListReservations",
        "ListChannels",
        "GetProgramGuide",
        "SearchPrograms",
    ] {
        let method = format!("nasne.v1.ProgramService/{method}");
        assert_eq!(
            api.connect(&method, json!({"deviceId":"synthetic"}), None)
                .await
                .1["code"],
            "unauthenticated"
        );
        assert_eq!(
            api.read(&method, json!({"deviceId":"wrong"})).await.1["code"],
            "not_found"
        );
    }
    for (method, body) in [
        (
            "ListRecordings",
            json!({"deviceId":"synthetic","pageSize":65}),
        ),
        (
            "ListReservations",
            json!({"deviceId":"synthetic","offset":1000001}),
        ),
        (
            "ListChannels",
            json!({"deviceId":"synthetic","broadcastingType":1}),
        ),
        (
            "GetProgramGuide",
            json!({"deviceId":"synthetic","broadcastingType":2}),
        ),
        (
            "GetProgramGuide",
            json!({"deviceId":"synthetic","broadcastingType":2,"startTime":"0","endTime":"86401"}),
        ),
        (
            "GetProgramGuide",
            json!({"deviceId":"synthetic","broadcastingType":2,"startTime":"10","endTime":"10"}),
        ),
        (
            "GetProgramGuide",
            json!({"deviceId":"synthetic","broadcastingType":2,"startTime":"-1","endTime":"10"}),
        ),
        ("SearchPrograms", json!({"deviceId":"synthetic"})),
        (
            "SearchPrograms",
            json!({"deviceId":"synthetic","query":" \u{3000} "}),
        ),
        (
            "SearchPrograms",
            json!({"deviceId":"synthetic","query":"あ".repeat(171)}),
        ),
        (
            "SearchPrograms",
            json!({"deviceId":"synthetic","query":"a","broadcastingTypes":[2,5]}),
        ),
        (
            "SearchPrograms",
            json!({"deviceId":"synthetic","query":"a","serviceId":65536}),
        ),
        (
            "SearchPrograms",
            json!({"deviceId":"synthetic","query":"a","pageSize":65}),
        ),
        (
            "SearchPrograms",
            json!({"deviceId":"synthetic","query":"a","offset":1000001}),
        ),
        (
            "SearchPrograms",
            json!({"deviceId":"synthetic","query":"a","startTime":"10","endTime":"10"}),
        ),
    ] {
        assert_eq!(
            api.read(&format!("nasne.v1.ProgramService/{method}"), body)
                .await
                .1["code"],
            "invalid_argument"
        );
    }
    for method in ["CreateReservation", "CancelReservation", "DeleteRecording"] {
        assert_eq!(
            api.read(
                &format!("nasne.v1.ProgramService/{method}"),
                json!({"deviceId":"synthetic"})
            )
            .await
            .1["code"],
            "permission_denied"
        );
    }
    assert!(mock.requests.lock().unwrap().is_empty());
}
