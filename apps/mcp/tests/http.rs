//! Streamable HTTP through the real API: access checks, statelessness, limits.

mod common;

use std::{process::Stdio, time::Duration};

use common::*;
use nasne_mcp::{
    Config, NasneMcp,
    http_server::{self, HttpConfig},
};
use reqwest::{RequestBuilder, StatusCode};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, BufReader},
    net::TcpListener,
    sync::oneshot,
    task::JoinHandle,
};

const MCP_TOKEN: &str = "synthetic-mcp-token-000000000000000";
const NAME: &str = include_str!("../../../tests/fixtures/status/box-name.json");
const STATUS: &str = include_str!("../../../tests/fixtures/status/box-status.json");

struct Http {
    url: String,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

async fn serve(api_origin: &str, token: Option<&str>, hosts: &str) -> Http {
    let config = Config::new(api_origin, TOKEN).unwrap();
    let http = HttpConfig::new("127.0.0.1:0", token, hosts, &config).unwrap();
    let listener = TcpListener::bind(http.address()).await.unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(http_server::serve(
        listener,
        NasneMcp::new(config),
        http,
        async {
            let _ = stopped.await;
        },
    ));
    Http { url, stop, task }
}

fn post(url: &str, body: &Value) -> RequestBuilder {
    reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(url)
        .header("accept", "application/json, text/event-stream")
        .timeout(Duration::from_secs(15))
        .json(body)
}

fn initialize() -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "synthetic-client", "version": "0"}
    }})
}

fn tool(name: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": name, "arguments": {}}})
}

#[tokio::test]
async fn serves_tools_without_a_session() {
    let mock = Mock::start(vec![(200, NAME), (200, STATUS)]).await;
    let api = Api::start(&mock.origin).await;
    let http = serve(&api.origin, Some(MCP_TOKEN), "").await;

    let response = post(&http.url, &initialize())
        .bearer_auth(MCP_TOKEN)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().get("mcp-session-id").is_none());
    let reply: Value = response.json().await.unwrap();
    assert_eq!(reply["result"]["serverInfo"]["name"], "nasne-mcp");

    // No session ID links this call to the handshake.
    let reply: Value = post(&http.url, &tool("get_device_status"))
        .bearer_auth(MCP_TOKEN)
        .header("mcp-protocol-version", "2025-06-18")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        reply["result"]["structuredContent"]["name"],
        "Synthetic nasne"
    );

    http.stop.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), http.task)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn rejects_missing_wrong_and_api_credentials_before_any_tool() {
    let mock = Mock::start(vec![]).await;
    let api = Api::start(&mock.origin).await;
    let http = serve(&api.origin, Some(MCP_TOKEN), "").await;
    let body = tool("get_device_status");
    for request in [
        post(&http.url, &body),
        post(&http.url, &body).bearer_auth("wrong"),
        post(&http.url, &body).bearer_auth(TOKEN),
        post(&http.url, &body).basic_auth("user", Some(MCP_TOKEN)),
        post(&http.url, &body)
            .bearer_auth(MCP_TOKEN)
            .header("authorization", "Bearer other"),
    ] {
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(response.headers()["www-authenticate"], "Bearer");
        assert!(response.bytes().await.unwrap().is_empty());
    }
    assert!(mock.paths().is_empty());
}

#[tokio::test]
async fn rejects_foreign_hosts_every_browser_origin_and_other_paths() {
    let mock = Mock::start(vec![]).await;
    let api = Api::start(&mock.origin).await;
    // Loopback without a token is where rebinding and cross-site requests matter most.
    let http = serve(&api.origin, None, "mcp.example.com").await;
    let list = tool("list_devices");
    let send = |request: RequestBuilder| async { request.send().await.unwrap().status() };

    assert_eq!(send(post(&http.url, &list)).await, StatusCode::OK);
    for (host, expected) in [
        ("mcp.example.com", StatusCode::OK),
        ("attacker.example", StatusCode::FORBIDDEN),
        ("mcp.example.com.attacker.example", StatusCode::FORBIDDEN),
    ] {
        let request = post(&http.url, &list).header("host", host);
        assert_eq!(send(request).await, expected, "{host}");
    }
    let own_origin = http.url.trim_end_matches("/mcp");
    for origin in ["https://attacker.example", "null", own_origin] {
        let request = post(&http.url, &list).header("origin", origin);
        assert_eq!(send(request).await, StatusCode::FORBIDDEN, "{origin}");
    }
    for path in ["/", "/mcp/", "/.well-known/oauth-protected-resource"] {
        let request = post(&format!("{own_origin}{path}"), &list);
        assert_eq!(send(request).await, StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn bounds_bodies_and_offers_no_event_stream() {
    let mock = Mock::start(vec![]).await;
    let api = Api::start(&mock.origin).await;
    let http = serve(&api.origin, None, "").await;
    let mut large = tool("list_devices");
    large["params"]["arguments"]["padding"] = json!("x".repeat(64 * 1024));
    let response = post(&http.url, &large).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let response = client
        .get(&http.url)
        .header("accept", "text/event-stream")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
}

fn command() -> tokio::process::Command {
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_nasne-mcp"));
    command
        .env_clear()
        .env("NASNE_API_TOKEN", TOKEN)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

#[tokio::test]
async fn binary_listens_without_stdin_and_logs_no_secrets() {
    let mut child = command()
        .env("NASNE_MCP_BIND", "127.0.0.1:0")
        .env("NASNE_MCP_TOKEN", MCP_TOKEN)
        .spawn()
        .unwrap();
    let mut stderr = BufReader::new(child.stderr.take().unwrap()).lines();
    let line = tokio::time::timeout(Duration::from_secs(10), stderr.next_line())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(
        line.contains("serving read-only tools at http://"),
        "{line}"
    );
    let url = &line[line.find("http://").unwrap()..];
    let status = post(url, &initialize()).send().await.unwrap().status();
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let status = post(url, &initialize())
        .bearer_auth(MCP_TOKEN)
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status, StatusCode::OK);
    child.kill().await.unwrap();
    while let Some(line) = stderr.next_line().await.unwrap() {
        assert!(!line.contains(MCP_TOKEN) && !line.contains(TOKEN), "{line}");
    }
    let mut stdout = Vec::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_end(&mut stdout)
        .await
        .unwrap();
    assert!(stdout.is_empty());
}

#[tokio::test]
async fn binary_refuses_unauthenticated_network_listeners() {
    for env in [
        vec![("NASNE_MCP_BIND", "0.0.0.0:0")],
        vec![("NASNE_MCP_BIND", "0.0.0.0:0"), ("NASNE_MCP_TOKEN", "")],
        vec![
            ("NASNE_MCP_BIND", "127.0.0.1:0"),
            ("NASNE_MCP_TOKEN", TOKEN),
        ],
    ] {
        let output = tokio::time::timeout(Duration::from_secs(10), command().envs(env).output())
            .await
            .unwrap()
            .unwrap();
        assert!(!output.status.success());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("NASNE_MCP_TOKEN must"), "{stderr}");
        assert!(!stderr.contains(TOKEN));
    }
}
