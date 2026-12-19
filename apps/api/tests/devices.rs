//! Multiple configured devices: listing order, routing, isolation, and configuration.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use connectrpc::{
    ErrorCode, Protocol, Server,
    client::{CallOptions, ClientConfig, HttpClient},
};
use nasne_api::{Config, DeviceConfig, devices_from_json, service};
use nasne_proto::nasne::v1::*;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    task::JoinHandle,
};

const TOKEN: &str = "synthetic-test-token-00000000000000";
const STATUS: &str = include_str!("../../../tests/fixtures/status/box-status.json");

/// Answers every connection with the next body, recording request lines.
struct Mock {
    origin: String,
    requests: Arc<Mutex<Vec<String>>>,
    task: JoinHandle<()>,
}

impl Mock {
    async fn start(replies: Vec<(String, Duration)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let task = tokio::spawn(async move {
            for (body, delay) in replies {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(stream.read_u8().await.unwrap());
                }
                let line = String::from_utf8(request).unwrap();
                recorded
                    .lock()
                    .unwrap()
                    .push(line.lines().next().unwrap().to_owned());
                tokio::time::sleep(delay).await;
                let reply = format!(
                    "HTTP/1.1 200 Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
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

    fn paths(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn name(value: &str) -> (String, Duration) {
    (
        format!(r#"{{"errorcode":0,"name":"{value}"}}"#),
        Duration::ZERO,
    )
}

fn status() -> (String, Duration) {
    (STATUS.into(), Duration::ZERO)
}

struct Api {
    origin: String,
    task: JoinHandle<Result<(), Box<dyn std::error::Error + Send + Sync>>>,
}

impl Api {
    async fn start(config: Config) -> Self {
        let server = Server::bind("127.0.0.1:0").await.unwrap();
        let address = server.local_addr().unwrap();
        let task = tokio::spawn(server.serve_with_service(service(config)));
        Self {
            origin: format!("http://{address}"),
            task,
        }
    }

    fn devices(&self) -> DeviceServiceClient<HttpClient> {
        DeviceServiceClient::new(
            HttpClient::plaintext_http2_only(),
            ClientConfig::new(self.origin.parse().unwrap())
                .with_protocol(Protocol::Grpc)
                .with_default_timeout(Duration::from_secs(10))
                .with_default_header("authorization", format!("Bearer {TOKEN}")),
        )
    }
}

impl Drop for Api {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn two_devices(living: &str, bedroom: &str) -> Config {
    Config::from_devices(
        vec![
            DeviceConfig::new("living", living).unwrap(),
            DeviceConfig::new("bedroom", bedroom).unwrap(),
        ],
        TOKEN,
    )
    .unwrap()
}

async fn status_of(
    client: &DeviceServiceClient<HttpClient>,
    id: &str,
) -> Result<String, ErrorCode> {
    client
        .get_device_status(GetDeviceStatusRequest {
            device_id: id.into(),
            ..Default::default()
        })
        .await
        .map(|response| response.into_owned().name)
        .map_err(|error| error.code)
}

#[tokio::test]
async fn devices_are_listed_in_order_and_each_id_reaches_only_its_own_device() {
    let living = Mock::start(vec![name("Living nasne"), status()]).await;
    let bedroom = Mock::start(vec![name("Bedroom nasne"), status()]).await;
    let api = Api::start(two_devices(&living.origin, &bedroom.origin)).await;
    let client = api.devices();

    let listed = client
        .list_devices(ListDevicesRequest::default())
        .await
        .unwrap()
        .into_owned()
        .devices;
    let ids: Vec<_> = listed.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, ["living", "bedroom"]);
    assert!(listed.iter().all(|d| !d.reservation_writes_enabled));
    assert!(living.paths().is_empty() && bedroom.paths().is_empty());

    assert_eq!(
        status_of(&client, "bedroom").await.unwrap(),
        "Bedroom nasne"
    );
    assert!(living.paths().is_empty());
    assert_eq!(bedroom.paths().len(), 2);
    assert_eq!(status_of(&client, "living").await.unwrap(), "Living nasne");
    assert_eq!(living.paths().len(), 2);

    assert_eq!(
        status_of(&client, "kitchen").await.unwrap_err(),
        ErrorCode::NotFound
    );
    assert_eq!(
        status_of(&client, "../living").await.unwrap_err(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(living.paths().len() + bedroom.paths().len(), 4);
}

#[tokio::test]
async fn a_saturated_or_unreachable_device_does_not_block_the_others() {
    // The first device stalls; the SDK serializes its requests behind the stall.
    let living = Mock::start(vec![("{}".into(), Duration::from_secs(30))]).await;
    let bedroom = Mock::start(vec![name("Bedroom nasne"), status()]).await;
    let api = Api::start(
        two_devices(&living.origin, &bedroom.origin)
            .with_device(DeviceConfig::new("offline", "http://127.0.0.1:9").unwrap())
            .unwrap(),
    )
    .await;
    let mut stalled = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let client = api.devices();
        stalled.spawn(async move {
            client
                .get_device_status_with_options(
                    GetDeviceStatusRequest {
                        device_id: "living".into(),
                        ..Default::default()
                    },
                    CallOptions::default().with_timeout(Duration::from_secs(3)),
                )
                .await
                .unwrap_err()
                .code
        });
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    let client = api.devices();
    assert_eq!(
        status_of(&client, "living").await.unwrap_err(),
        ErrorCode::ResourceExhausted
    );
    assert_eq!(
        status_of(&client, "bedroom").await.unwrap(),
        "Bedroom nasne"
    );
    assert_eq!(
        status_of(&client, "offline").await.unwrap_err(),
        ErrorCode::Unavailable
    );
    while let Some(code) = stalled.join_next().await {
        assert_eq!(code.unwrap(), ErrorCode::DeadlineExceeded);
    }
    assert_eq!(living.paths().len(), 1);
}

#[test]
fn device_lists_require_unique_ids_and_a_bounded_count() {
    let device = |id: &str| DeviceConfig::new(id, "http://127.0.0.1:9").unwrap();
    assert_eq!(
        Config::from_devices(Vec::new(), TOKEN).err().unwrap(),
        "at least one device must be configured"
    );
    assert_eq!(
        Config::from_devices(vec![device("a"), device("a")], TOKEN)
            .err()
            .unwrap(),
        "device IDs must be unique"
    );
    let many = |count: usize| (0..count).map(|i| device(&format!("d{i}"))).collect();
    assert!(Config::from_devices(many(16), TOKEN).is_ok());
    assert_eq!(
        Config::from_devices(many(17), TOKEN).err().unwrap(),
        "at most 16 devices can be configured"
    );
    assert!(Config::from_devices(vec![device("a")], "short").is_err());
    // Distinct devices may share a host with different ports or proxies.
    assert!(Config::from_devices(vec![device("a"), device("b")], TOKEN).is_ok());
}

#[test]
fn device_json_is_validated_without_echoing_values() {
    let devices = devices_from_json(
        r#"[
            {"id":"living","origin":"http://127.0.0.1:64210"},
            {"id":"bedroom","origin":"http://127.0.0.1:64310",
             "media_origin":"http://127.0.0.1:64320","schedule_origin":""}
        ]"#,
    )
    .unwrap();
    assert_eq!(devices.len(), 2);
    assert!(Config::from_devices(devices, TOKEN).is_ok());
    for (json, expected) in [
        ("", None),
        ("{}", None),
        (r#"[{"id":"a"}]"#, None),
        (
            r#"[{"id":"a","origin":"http://127.0.0.1:9","private":"x"}]"#,
            None,
        ),
        (r#"[{"id":"a","origin":42}]"#, None),
        (
            r#"[{"id":"private/id","origin":"http://127.0.0.1:9"}]"#,
            Some("device ID must contain 1-64 ASCII letters, digits, underscores or hyphens"),
        ),
        (
            r#"[{"id":"a","origin":"http://user:private@127.0.0.1"}]"#,
            Some("invalid device HTTP origin"),
        ),
        (
            r#"[{"id":"a","origin":"http://127.0.0.1:9","media_origin":"private"}]"#,
            Some("invalid server media origin"),
        ),
        (
            r#"[{"id":"a","origin":"http://127.0.0.1:9","schedule_origin":"ftp://private"}]"#,
            Some("invalid server schedule origin"),
        ),
    ] {
        let error = devices_from_json(json).err().unwrap();
        assert!(!error.contains("private"), "{error}");
        if let Some(expected) = expected {
            assert_eq!(error, expected);
        }
    }
    assert!(devices_from_json("[]").unwrap().is_empty());
}

#[test]
fn binary_rejects_ambiguous_or_invalid_device_lists_before_listening() {
    let list = r#"[{"id":"a","origin":"http://127.0.0.1:9"}]"#;
    for vars in [
        vec![("NASNE_DEVICES", list), ("NASNE_DEVICE_ID", "a")],
        vec![
            ("NASNE_DEVICES", list),
            ("NASNE_ORIGIN", "http://127.0.0.1:9"),
        ],
        vec![
            ("NASNE_DEVICES", list),
            ("NASNE_MEDIA_ORIGIN", "http://127.0.0.1:9"),
        ],
        vec![("NASNE_DEVICES", "[]")],
        vec![(
            "NASNE_DEVICES",
            r#"[{"id":"a","origin":"http://private@x"}]"#,
        )],
        vec![(
            "NASNE_DEVICES",
            r#"[{"id":"a","origin":"http://127.0.0.1:9"},{"id":"a","origin":"http://127.0.0.1:8"}]"#,
        )],
        vec![("NASNE_DEVICES", "private")],
    ] {
        let mut process = std::process::Command::new(env!("CARGO_BIN_EXE_nasne-api"));
        for name in [
            "NASNE_DEVICES",
            "NASNE_DEVICE_ID",
            "NASNE_ORIGIN",
            "NASNE_MEDIA_ORIGIN",
            "NASNE_SCHEDULE_ORIGIN",
            "NASNE_API_WRITE_TOKEN",
        ] {
            process.env_remove(name);
        }
        process
            .env("NASNE_API_TOKEN", TOKEN)
            .env("NASNE_API_BIND", "127.0.0.1:0");
        for (name, value) in &vars {
            process.env(name, value);
        }
        let output = process.output().unwrap();
        assert!(!output.status.success(), "{vars:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(!stderr.contains("private"), "{stderr}");
        assert!(!stderr.contains("listening"));
        assert!(output.stdout.is_empty());
    }
}
