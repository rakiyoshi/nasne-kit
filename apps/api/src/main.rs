use connectrpc::Server;
use nasne_api::{Config, DeviceConfig};
use std::net::SocketAddr;

fn required_env(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("{name} must be set to valid Unicode"))
}

/// A set, non-empty variable as Unicode; unset and empty both mean absent.
fn optional_env(name: &str) -> Result<Option<String>, String> {
    match std::env::var_os(name) {
        Some(value) if !value.is_empty() => value
            .into_string()
            .map(Some)
            .map_err(|_| format!("{name} must be valid Unicode")),
        _ => Ok(None),
    }
}

const SINGLE_DEVICE: [&str; 4] = [
    "NASNE_DEVICE_ID",
    "NASNE_ORIGIN",
    "NASNE_MEDIA_ORIGIN",
    "NASNE_SCHEDULE_ORIGIN",
];

fn devices() -> Result<Vec<DeviceConfig>, Box<dyn std::error::Error + Send + Sync>> {
    if let Some(json) = optional_env("NASNE_DEVICES")? {
        for name in SINGLE_DEVICE {
            if optional_env(name)?.is_some() {
                return Err(format!("{name} cannot be combined with NASNE_DEVICES").into());
            }
        }
        return Ok(nasne_api::devices_from_json(&json)?);
    }
    let mut device = DeviceConfig::new(
        &required_env("NASNE_DEVICE_ID")?,
        &required_env("NASNE_ORIGIN")?,
    )?;
    if let Some(origin) = optional_env("NASNE_MEDIA_ORIGIN")? {
        device = device.with_media_origin(&origin)?;
    }
    if let Some(origin) = optional_env("NASNE_SCHEDULE_ORIGIN")? {
        device = device.with_schedule_origin(&origin)?;
    }
    Ok(vec![device])
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let devices = devices()?;
    let token = required_env("NASNE_API_TOKEN")?;
    let mut config = Config::from_devices(devices, &token)?;
    if let Some(write) = optional_env("NASNE_API_WRITE_TOKEN")? {
        config = config.with_write_token(&write)?;
    }
    let address = bind_address(std::env::var("NASNE_API_BIND"))?;
    let server = Server::bind(address).await?;
    eprintln!("nasne-api listening on http://{}", server.local_addr()?);
    server
        .serve_with_service_and_shutdown(nasne_api::service(config), async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}

fn bind_address(value: Result<String, std::env::VarError>) -> Result<SocketAddr, &'static str> {
    match value {
        Ok(value) => value
            .parse()
            .map_err(|_| "NASNE_API_BIND must be an IP address and port"),
        Err(std::env::VarError::NotPresent) => Ok(SocketAddr::from(([127, 0, 0, 1], 8080))),
        Err(_) => Err("NASNE_API_BIND must be valid Unicode"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bind_address_defaults_to_loopback_and_accepts_container_listeners() {
        assert_eq!(
            bind_address(Err(std::env::VarError::NotPresent)).unwrap(),
            "127.0.0.1:8080".parse::<SocketAddr>().unwrap()
        );
        for address in ["0.0.0.0:8080", "127.0.0.1:0", "[::1]:8080"] {
            assert_eq!(
                bind_address(Ok(address.into())).unwrap(),
                address.parse::<SocketAddr>().unwrap()
            );
        }
        for address in ["", "localhost:8080", "0.0.0.0:65536", "private-invalid"] {
            assert_eq!(
                bind_address(Ok(address.into())).unwrap_err(),
                "NASNE_API_BIND must be an IP address and port"
            );
        }
        assert!(bind_address(Err(std::env::VarError::NotUnicode("private".into()))).is_err());
    }
}
