//! Binary checks: stdout carries only JSON-RPC, logs go to stderr, and
//! configuration failures neither listen nor print secrets.

use std::{process::Stdio, time::Duration};

use connectrpc::Server;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    process::Command,
};

const WRITE: &str = "synthetic-write-token-00000000000000";
const TOKEN: &str = "synthetic-test-token-00000000000000";

async fn closed_origin() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    origin
}

fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nasne-mcp"));
    command
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

#[tokio::test]
async fn stdout_carries_only_json_rpc_and_logs_go_to_stderr() {
    check_stdio("", 7).await;
    check_stdio(WRITE, 9).await;
}

async fn check_stdio(write_token: &str, tool_count: usize) {
    // The API is up; its configured device is unreachable.
    let server = Server::bind("127.0.0.1:0").await.unwrap();
    let api = format!("http://{}", server.local_addr().unwrap());
    let config = nasne_api::Config::new("synthetic", &closed_origin().await, TOKEN).unwrap();
    let task = tokio::spawn(server.serve_with_service(nasne_api::service(config)));

    let mut child = command()
        .env("NASNE_API_ORIGIN", &api)
        .env("NASNE_API_TOKEN", TOKEN)
        .env("NASNE_API_WRITE_TOKEN", write_token)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap()).lines();
    let messages = [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "synthetic-client", "version": "0"}
        }}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "get_device_status", "arguments": {}
        }}),
    ];
    let mut replies = Vec::new();
    for message in messages {
        stdin
            .write_all(format!("{message}\n").as_bytes())
            .await
            .unwrap();
        if message.get("id").is_none() {
            continue;
        }
        let line = tokio::time::timeout(Duration::from_secs(15), stdout.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let reply: Value = serde_json::from_str(&line).expect("stdout must be JSON-RPC");
        assert_eq!(reply["jsonrpc"], "2.0");
        assert_eq!(reply["id"], message["id"]);
        replies.push(reply);
    }
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "nasne-mcp");
    assert_eq!(
        replies[1]["result"]["tools"].as_array().unwrap().len(),
        tool_count
    );
    let call = &replies[2]["result"];
    assert_eq!(call["isError"], true);
    assert!(
        call["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("(unavailable)")
    );

    // Closing stdin ends the session cleanly.
    drop(stdin);
    let status = tokio::time::timeout(Duration::from_secs(10), child.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(status.success());
    assert!(stdout.next_line().await.unwrap().is_none());
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .await
        .unwrap();
    assert!(stderr.contains("serving tools over stdio"), "{stderr}");
    assert!(stderr.contains("API request failed"), "{stderr}");
    assert!(!stderr.contains(TOKEN));
    assert!(!stderr.contains(WRITE));
    task.abort();
}

#[tokio::test]
async fn invalid_configuration_exits_without_output_or_secrets() {
    let secret = "synthetic secret token with spaces 000000";
    for env in [
        vec![],
        vec![("NASNE_API_TOKEN", secret)],
        vec![
            ("NASNE_API_TOKEN", TOKEN),
            ("NASNE_API_ORIGIN", "http://user:hunter2@127.0.0.1:8080"),
        ],
        vec![("NASNE_API_TOKEN", TOKEN), ("NASNE_API_WRITE_TOKEN", TOKEN)],
        vec![
            ("NASNE_API_TOKEN", TOKEN),
            ("NASNE_API_WRITE_TOKEN", secret),
        ],
    ] {
        let output = command().envs(env).output().await.unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        for value in [secret, TOKEN, "hunter2"] {
            assert!(!stderr.contains(value), "{stderr}");
        }
        assert!(stderr.contains("must"), "{stderr}");
    }
}
