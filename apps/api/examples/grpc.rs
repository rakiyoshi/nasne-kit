use std::time::Duration;

use connectrpc::{
    Protocol,
    client::{ClientConfig, HttpClient},
};
use nasne_proto::nasne::v1::{DeviceServiceClient, ListDevicesRequest};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let token = std::env::var("NASNE_API_TOKEN").map_err(|_| "set NASNE_API_TOKEN")?;
    let client = DeviceServiceClient::new(
        HttpClient::plaintext_http2_only(),
        ClientConfig::new("http://127.0.0.1:8080".parse()?)
            .with_protocol(Protocol::Grpc)
            .with_default_timeout(Duration::from_secs(10))
            .with_default_header("authorization", format!("Bearer {token}")),
    );
    let response = client.list_devices(ListDevicesRequest::default()).await?;
    for device in &response.view().devices {
        println!("{}", device.id);
    }
    Ok(())
}
