use nasne_mcp::{
    Config, NasneMcp,
    http_server::{self, HttpConfig},
};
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
    if let Some(write) = optional_env("NASNE_API_WRITE_TOKEN")? {
        config = config.with_write_token(&write)?;
    }
    let tools = if config.writes_enabled() {
        "read and reservation"
    } else {
        "read-only"
    };
    if let Some(bind) = optional_env("NASNE_MCP_BIND")? {
        let token = optional_env("NASNE_MCP_TOKEN")?;
        let hosts = optional_env("NASNE_MCP_ALLOWED_HOSTS")?.unwrap_or_default();
        let http = HttpConfig::new(&bind, token.as_deref(), &hosts, &config)?;
        if !http.requires_token() {
            tracing::warn!(
                "NASNE_MCP_TOKEN is not set; every local process can use the tools, \
                 so a proxy in front of this server must authenticate remote users"
            );
        }
        let listener = tokio::net::TcpListener::bind(http.address()).await?;
        tracing::info!(
            "nasne-mcp serving {tools} tools at http://{}/mcp",
            listener.local_addr()?
        );
        http_server::serve(listener, NasneMcp::new(config), http, async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await;
    } else {
        tracing::info!("nasne-mcp serving {tools} tools over stdio");
        let service = NasneMcp::new(config).serve(stdio()).await?;
        tokio::select! {
            result = service.waiting() => { result?; }
            _ = tokio::signal::ctrl_c() => {}
        }
    }
    tracing::info!("nasne-mcp stopped");
    Ok(())
}

/// Reads a variable, treating an empty value as unset so Compose can always pass it.
fn optional_env(name: &'static str) -> Result<Option<String>, String> {
    match std::env::var(name) {
        Ok(value) => Ok(Some(value).filter(|v| !v.is_empty())),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(_) => Err(format!("{name} must be valid Unicode")),
    }
}
