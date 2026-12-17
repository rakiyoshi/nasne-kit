use std::time::Duration;

use connectrpc::{
    ErrorCode, Protocol, Server,
    client::{ClientConfig, HttpClient},
};
use nasne_proto::nasne::v1::{ConnectivityServiceClient, EchoRequest};

#[tokio::test]
async fn grpc_round_trip_and_input_limits() {
    let server = Server::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let task = tokio::spawn(
        server.serve_with_service(nasne_api::service(
            nasne_api::Config::new(
                "synthetic",
                "http://127.0.0.1:9",
                "synthetic-test-token-00000000000000",
            )
            .unwrap(),
        )),
    );
    let client = ConnectivityServiceClient::new(
        HttpClient::plaintext_http2_only(),
        ClientConfig::new(format!("http://{address}").parse().unwrap())
            .with_protocol(Protocol::Grpc)
            .with_default_timeout(Duration::from_secs(5)),
    );

    for text in [
        String::new(),
        "Hello, 世界 🦀".into(),
        "a".repeat(1023),
        "a".repeat(1024),
    ] {
        let response = client
            .echo(EchoRequest {
                text: text.clone(),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(response.view().text, text);
    }
    for text in ["a".repeat(1025), "é".repeat(513)] {
        let error = client
            .echo(EchoRequest {
                text,
                ..Default::default()
            })
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument);
    }
    let error = client
        .echo(EchoRequest {
            text: "a".repeat(17 * 1024),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::ResourceExhausted);
    task.abort();
    let _ = task.await;
}
