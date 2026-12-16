use std::time::Duration;

use connectrpc::{
    Protocol,
    client::{ClientConfig, HttpClient},
};
use nasne_proto::nasne::v1::{ConnectivityServiceClient, EchoRequest};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let client = ConnectivityServiceClient::new(
        HttpClient::plaintext_http2_only(),
        ClientConfig::new("http://127.0.0.1:8080".parse()?)
            .with_protocol(Protocol::Grpc)
            .with_default_timeout(Duration::from_secs(5)),
    );
    let response = client
        .echo(EchoRequest {
            text: "Hello from Rust gRPC".into(),
            ..Default::default()
        })
        .await?;
    assert_eq!(response.view().text, "Hello from Rust gRPC");
    println!("{}", response.view().text);
    Ok(())
}
