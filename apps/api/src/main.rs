use connectrpc::Server;
use nasne_api::Config;

fn required_env(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("{name} must be set to valid Unicode"))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let device_id = required_env("NASNE_DEVICE_ID")?;
    let origin = required_env("NASNE_ORIGIN")?;
    let token = required_env("NASNE_API_TOKEN")?;
    let config = Config::new(&device_id, &origin, &token)?;
    let server = Server::bind("127.0.0.1:8080").await?;
    eprintln!("nasne-api listening on http://127.0.0.1:8080 (read-only)");
    server
        .serve_with_service_and_shutdown(nasne_api::service(config), async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}
