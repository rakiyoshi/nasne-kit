//! End-to-end checks: synthetic nasne mock -> nasne-api -> nasne-mcp -> MCP client.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use connectrpc::Server;
use nasne_mcp::{Config, NasneMcp};
use rmcp::{
    RoleClient, ServiceExt,
    model::{CallToolRequestParams, CallToolResult},
    service::{RunningService, ServiceError},
};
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
const INFO_ZERO: &str = r#"{"errorcode":0,"HDD":{"id":0,"name":"Internal","totalVolumeSize":18446744073709551615,"freeVolumeSize":0}}"#;

/// Loopback nasne mock that answers each connection with the next reply.
struct Mock {
    origin: String,
    requests: Arc<Mutex<Vec<String>>>,
    task: JoinHandle<()>,
}

impl Mock {
    async fn start(replies: Vec<(u16, &'static str)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let task = tokio::spawn(async move {
            for (status, body) in replies {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(stream.read_u8().await.unwrap());
                    assert!(request.len() < 8192);
                }
                let line = String::from_utf8(request).unwrap();
                let path = line.split(' ').nth(1).unwrap().to_owned();
                recorded.lock().unwrap().push(path);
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

    fn paths(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn closed_origin() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    origin
}

struct Api {
    origin: String,
    task: JoinHandle<Result<(), Box<dyn std::error::Error + Send + Sync>>>,
}

impl Api {
    async fn start(device_origin: &str) -> Self {
        Self::serve(nasne_api::Config::new("synthetic", device_origin, TOKEN).unwrap()).await
    }

    async fn serve(config: nasne_api::Config) -> Self {
        let server = Server::bind("127.0.0.1:0").await.unwrap();
        let address = server.local_addr().unwrap();
        let task = tokio::spawn(server.serve_with_service(nasne_api::service(config)));
        Self {
            origin: format!("http://{address}"),
            task,
        }
    }
}

impl Drop for Api {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn connect(api_origin: &str, token: &str) -> RunningService<RoleClient, ()> {
    let (server_io, client_io) = tokio::io::duplex(64 * 1024);
    let server = NasneMcp::new(Config::new(api_origin, token).unwrap());
    let (server, client) = tokio::join!(server.serve(server_io), ().serve(client_io));
    let server = server.unwrap();
    tokio::spawn(async move {
        let _ = server.waiting().await;
    });
    client.unwrap()
}

async fn call(
    client: &RunningService<RoleClient, ()>,
    tool: &'static str,
    arguments: Value,
) -> Result<CallToolResult, ServiceError> {
    let params =
        CallToolRequestParams::new(tool).with_arguments(arguments.as_object().unwrap().clone());
    tokio::time::timeout(Duration::from_secs(15), client.call_tool(params))
        .await
        .unwrap()
}

fn structured(result: CallToolResult) -> Value {
    assert_eq!(result.is_error, Some(false), "{result:?}");
    let value = result.structured_content.unwrap();
    let text = result
        .content
        .first()
        .unwrap()
        .as_text()
        .unwrap()
        .text
        .clone();
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), value);
    value
}

fn tool_error(result: CallToolResult) -> String {
    assert_eq!(result.is_error, Some(true), "{result:?}");
    assert!(result.structured_content.is_none());
    result
        .content
        .first()
        .unwrap()
        .as_text()
        .unwrap()
        .text
        .clone()
}

#[tokio::test]
async fn discovers_exactly_three_read_only_tools() {
    let api = Api::start(&closed_origin().await).await;
    let client = connect(&api.origin, TOKEN).await;
    let info = client.peer_info().unwrap();
    assert_eq!(info.server_info.as_ref().unwrap().name, "nasne-mcp");
    assert!(info.capabilities.tools.is_some());
    assert!(info.capabilities.resources.is_none());
    assert!(info.capabilities.prompts.is_none());

    let mut tools = client.list_all_tools().await.unwrap();
    tools.sort_by(|a, b| a.name.cmp(&b.name));
    let names: Vec<_> = tools.iter().map(|tool| tool.name.as_ref()).collect();
    assert_eq!(
        names,
        ["get_device_status", "get_storage_info", "list_devices"]
    );
    for tool in &tools {
        let annotations = tool.annotations.as_ref().unwrap();
        assert_eq!(annotations.read_only_hint, Some(true));
        assert_eq!(annotations.destructive_hint, Some(false));
        assert_eq!(annotations.idempotent_hint, Some(true));
        assert_eq!(annotations.open_world_hint, Some(false));
        assert!(tool.description.as_ref().unwrap().contains("Read-only"));
        assert!(tool.output_schema.is_some());
        let schema = Value::Object((*tool.input_schema).clone());
        assert_eq!(schema["additionalProperties"], json!(false));
        assert!(schema.get("required").is_none_or(|r| r == &json!([])));
        let device_id = &schema["properties"]["device_id"];
        assert_eq!(device_id.is_object(), tool.name != "list_devices");
    }
    assert!(
        Value::Object((*tools[1].input_schema).clone())["properties"]["storage_id"].is_object()
    );
}

#[tokio::test]
async fn reads_device_status_through_the_api() {
    let mock = Mock::start(vec![(200, NAME), (200, STATUS), (200, NAME), (200, STATUS)]).await;
    let api = Api::start(&mock.origin).await;
    let client = connect(&api.origin, TOKEN).await;
    let expected = json!({
        "device_id": "synthetic",
        "name": "Synthetic nasne",
        "tuning_status": {
            "status": "987",
            "network_id": 1,
            "transport_stream_id": 2,
            "service_id": 3
        }
    });
    // An omitted device ID resolves the single configured device without hardware access.
    let omitted = structured(call(&client, "get_device_status", json!({})).await.unwrap());
    assert_eq!(omitted, expected);
    let explicit = structured(
        call(
            &client,
            "get_device_status",
            json!({"device_id": "synthetic"}),
        )
        .await
        .unwrap(),
    );
    assert_eq!(explicit, expected);
    assert_eq!(
        mock.paths(),
        ["/status/boxNameGet", "/status/boxStatusListGet"].repeat(2)
    );
}

#[tokio::test]
async fn reads_every_listed_disk_or_one_selected_disk() {
    let mock = Mock::start(vec![
        (200, HDDS),
        (200, INFO_ZERO),
        (200, INFO),
        (200, HDDS),
        (200, INFO),
    ])
    .await;
    let api = Api::start(&mock.origin).await;
    let client = connect(&api.origin, TOKEN).await;
    let zero = json!({
        "id": 0,
        "name": "Internal",
        "total_bytes": "18446744073709551615",
        "used_bytes": null,
        "free_bytes": "0",
        "internal_flag": "1",
        "mount_status": "1",
        "register_flag": "1"
    });
    let seven = json!({
        "id": 7,
        "name": "Synthetic HDD",
        "total_bytes": "1000000000000",
        "used_bytes": "400000000000",
        "free_bytes": "600000000000",
        "internal_flag": "0",
        "mount_status": "987",
        "register_flag": "1"
    });
    let all = structured(call(&client, "get_storage_info", json!({})).await.unwrap());
    assert_eq!(
        all,
        json!({"device_id": "synthetic", "storage": [zero, seven.clone()]})
    );
    let one = structured(
        call(
            &client,
            "get_storage_info",
            json!({"device_id": "synthetic", "storage_id": 7}),
        )
        .await
        .unwrap(),
    );
    assert_eq!(one, json!({"device_id": "synthetic", "storage": [seven]}));
    assert_eq!(
        mock.paths(),
        [
            "/status/HDDListGet",
            "/status/HDDInfoGet?id=0",
            "/status/HDDInfoGet?id=7",
            "/status/HDDListGet",
            "/status/HDDInfoGet?id=7",
        ]
    );
}

#[tokio::test]
async fn reports_failures_without_partial_results_and_recovers() {
    let mock = Mock::start(vec![
        (200, HDDS),
        (200, INFO_ZERO),
        (500, "{}"),
        (200, HDDS),
        (200, r#"{"errorcode":1}"#),
        (200, HDDS),
        (200, NAME),
        (200, STATUS),
    ])
    .await;
    let api = Api::start(&mock.origin).await;
    let client = connect(&api.origin, TOKEN).await;
    let error = tool_error(call(&client, "get_storage_info", json!({})).await.unwrap());
    assert_eq!(
        error,
        "the device or the API is unavailable (unavailable); retry later or check the API"
    );
    let error = tool_error(
        call(&client, "get_storage_info", json!({"storage_id": 7}))
            .await
            .unwrap(),
    );
    assert!(error.contains("(failed_precondition)"), "{error}");
    let error = tool_error(
        call(&client, "get_storage_info", json!({"storage_id": 3}))
            .await
            .unwrap(),
    );
    assert!(error.contains("storage_id is not in the device's current HDD list"));
    // A later request reads the device again.
    structured(call(&client, "get_device_status", json!({})).await.unwrap());
    assert_eq!(mock.paths().len(), 8);
}

#[tokio::test]
async fn maps_device_and_api_failures_to_fixed_messages() {
    // Stopped device: the API is reachable but the device is not.
    let api = Api::start(&closed_origin().await).await;
    let client = connect(&api.origin, TOKEN).await;
    let error = tool_error(call(&client, "get_device_status", json!({})).await.unwrap());
    assert_eq!(
        error,
        "the device or the API is unavailable (unavailable); retry later or check the API"
    );
    assert!(!error.contains("127.0.0.1"));
    let error = tool_error(
        call(&client, "get_device_status", json!({"device_id": "other"}))
            .await
            .unwrap(),
    );
    assert!(error.contains("(not_found)"), "{error}");
    let error = tool_error(
        call(
            &client,
            "get_storage_info",
            json!({"device_id": "../secret"}),
        )
        .await
        .unwrap(),
    );
    assert!(error.starts_with("device_id must contain"));

    // A rejected MCP credential never echoes the configured token.
    let other_token = "another-synthetic-token-000000000000";
    let rejected = connect(&api.origin, other_token).await;
    let error = tool_error(
        call(&rejected, "get_storage_info", json!({}))
            .await
            .unwrap(),
    );
    assert!(error.contains("(unauthenticated)"), "{error}");
    assert!(!error.contains(other_token));

    // Stopped API.
    let stopped = closed_origin().await;
    let offline = connect(&stopped, TOKEN).await;
    for tool in ["get_device_status", "get_storage_info"] {
        let error = tool_error(call(&offline, tool, json!({})).await.unwrap());
        assert!(error.contains("(unavailable)"), "{error}");
        assert!(!error.contains(&stopped));
    }
}

#[tokio::test]
async fn rejects_unknown_or_invalid_arguments_before_any_rpc() {
    let api = Api::start(&closed_origin().await).await;
    let client = connect(&api.origin, TOKEN).await;
    for arguments in [
        json!({"storage": 1}),
        json!({"storage_id": -1}),
        json!({"device_id": 7}),
    ] {
        // The API's device is offline, so reaching it would report `unavailable` instead.
        let error = tool_error(call(&client, "get_storage_info", arguments).await.unwrap());
        assert!(
            error.starts_with("failed to deserialize parameters"),
            "{error}"
        );
    }
    let error = call(&client, "delete_recording", json!({}))
        .await
        .unwrap_err();
    assert!(matches!(error, ServiceError::McpError(_)), "{error:?}");
}

#[tokio::test]
async fn lists_devices_and_requires_an_id_when_several_are_configured() {
    let bedroom = Mock::start(vec![(200, NAME), (200, STATUS)]).await;
    let offline = closed_origin().await;
    let config = nasne_api::Config::from_devices(
        vec![
            nasne_api::DeviceConfig::new("living", &offline).unwrap(),
            nasne_api::DeviceConfig::new("bedroom", &bedroom.origin).unwrap(),
        ],
        TOKEN,
    )
    .unwrap();
    let api = Api::serve(config).await;
    let client = connect(&api.origin, TOKEN).await;

    let listed = structured(call(&client, "list_devices", json!({})).await.unwrap());
    assert_eq!(
        listed,
        json!({"devices": [{"id": "living"}, {"id": "bedroom"}]})
    );
    for tool in ["get_device_status", "get_storage_info"] {
        let error = tool_error(call(&client, tool, json!({})).await.unwrap());
        assert!(error.contains("device_id is required"), "{error}");
        assert!(error.contains("list_devices"), "{error}");
    }
    assert!(bedroom.paths().is_empty());
    let status = structured(
        call(
            &client,
            "get_device_status",
            json!({"device_id": "bedroom"}),
        )
        .await
        .unwrap(),
    );
    assert_eq!(status["device_id"], "bedroom");
    assert_eq!(status["name"], "Synthetic nasne");
    let error = tool_error(
        call(
            &client,
            "get_device_status",
            json!({"device_id": "kitchen"}),
        )
        .await
        .unwrap(),
    );
    assert!(error.contains("not_found"), "{error}");
    // The tool takes no arguments; unknown fields are rejected.
    let extra = call(&client, "list_devices", json!({"device_id": "living"})).await;
    assert!(extra.is_err() || extra.unwrap().is_error == Some(true));
}
