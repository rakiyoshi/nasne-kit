//! Shared loopback nasne mock, real API server, and in-process MCP client.
#![allow(dead_code)]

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
use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    task::JoinHandle,
};

pub const TOKEN: &str = "synthetic-test-token-00000000000000";

/// Loopback nasne mock that answers each connection with the next reply.
pub struct Mock {
    pub origin: String,
    requests: Arc<Mutex<Vec<(String, String)>>>,
    task: JoinHandle<()>,
}

impl Mock {
    pub async fn start(replies: Vec<(u16, &'static str)>) -> Self {
        Self::serve(
            replies
                .into_iter()
                .map(|(status, body)| (status, body.into()))
                .collect(),
        )
        .await
    }

    pub async fn serve(replies: Vec<(u16, Vec<u8>)>) -> Self {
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
                let headers = String::from_utf8(request).unwrap();
                let length = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                assert!(length < 8192);
                let mut payload = vec![0; length];
                stream.read_exact(&mut payload).await.unwrap();
                let path = headers.split(' ').nth(1).unwrap().to_owned();
                let payload = String::from_utf8_lossy(&payload).into_owned();
                recorded.lock().unwrap().push((path, payload));
                let reply = format!(
                    "HTTP/1.1 {status} Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
                let _ = stream.write_all(&body).await;
            }
        });
        Self {
            origin,
            requests,
            task,
        }
    }

    pub fn paths(&self) -> Vec<String> {
        let requests = self.requests.lock().unwrap();
        requests.iter().map(|(path, _)| path.clone()).collect()
    }

    pub fn payloads(&self) -> Vec<String> {
        let requests = self.requests.lock().unwrap();
        requests.iter().map(|(_, body)| body.clone()).collect()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub async fn closed_origin() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    origin
}

pub struct Api {
    pub origin: String,
    task: JoinHandle<Result<(), Box<dyn std::error::Error + Send + Sync>>>,
}

impl Api {
    pub async fn start(device_origin: &str) -> Self {
        Self::serve(nasne_api::Config::new("synthetic", device_origin, TOKEN).unwrap()).await
    }

    pub async fn serve(config: nasne_api::Config) -> Self {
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

pub async fn connect(api_origin: &str, token: &str) -> RunningService<RoleClient, ()> {
    connect_with(Config::new(api_origin, token).unwrap()).await
}

pub async fn connect_with(config: Config) -> RunningService<RoleClient, ()> {
    let (server_io, client_io) = tokio::io::duplex(64 * 1024);
    let server = NasneMcp::new(config);
    let (server, client) = tokio::join!(server.serve(server_io), ().serve(client_io));
    let server = server.unwrap();
    tokio::spawn(async move {
        let _ = server.waiting().await;
    });
    client.unwrap()
}

pub async fn call(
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

pub fn structured(result: CallToolResult) -> Value {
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

pub fn tool_error(result: CallToolResult) -> String {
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

/// Replies to a full guide read of two channels: channel list, version table,
/// network identity, and the committed eight-day guide.
pub fn guide_replies() -> Vec<(u16, Vec<u8>)> {
    let channels = r#"{"errorcode":0,"channel":[
        {"networkId":102,"transportStreamId":12,"serviceId":101,"serviceType":1,"channelNumber":11,"serviceName":"Synthetic One"},
        {"networkId":102,"transportStreamId":12,"serviceId":102,"serviceType":1}
    ]}"#;
    let version = include_bytes!("../../../../tests/fixtures/programs/synthetic-version.bin");
    let network = br#"{"errorcode":0,"macAddr":"02:00:00:12:34:56"}"#;
    let guide = include_bytes!("../../../../tests/fixtures/programs/synthetic-guide.bin");
    vec![
        (200, channels.into()),
        (200, version.to_vec()),
        (200, network.to_vec()),
        (200, guide.to_vec()),
    ]
}
