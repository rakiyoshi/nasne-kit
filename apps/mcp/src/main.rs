use nasne_mcp::{Config, NasneMcp};
use rmcp::{ServiceExt, transport::stdio};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Standard output carries only MCP JSON-RPC messages; every log goes to stderr.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .init();
    let origin = match std::env::var("NASNE_API_ORIGIN") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => "http://127.0.0.1:8080".into(),
        Err(_) => return Err("NASNE_API_ORIGIN must be valid Unicode".into()),
    };
    let token = std::env::var("NASNE_API_TOKEN")
        .map_err(|_| "NASNE_API_TOKEN must be set to valid Unicode")?;
    let mut config = Config::new(&origin, &token)?;
    // Empty means disabled, so Compose can always pass the variable.
    match std::env::var("NASNE_API_WRITE_TOKEN") {
        Ok(write) if !write.is_empty() => config = config.with_write_token(&write)?,
        Ok(_) | Err(std::env::VarError::NotPresent) => {}
        Err(_) => return Err("NASNE_API_WRITE_TOKEN must be valid Unicode".into()),
    }
    if config.writes_enabled() {
        tracing::info!("nasne-mcp serving read and reservation tools over stdio");
    } else {
        tracing::info!("nasne-mcp serving read-only tools over stdio");
    }
    let service = NasneMcp::new(config).serve(stdio()).await?;
    tokio::select! {
        result = service.waiting() => { result?; }
        _ = tokio::signal::ctrl_c() => {}
    }
    tracing::info!("nasne-mcp stopped");
    Ok(())
}
