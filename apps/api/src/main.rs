use connectrpc::Server;
use nasne_api::Config;
use std::net::SocketAddr;

fn required_env(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("{name} must be set to valid Unicode"))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let device_id = required_env("NASNE_DEVICE_ID")?;
    let origin = required_env("NASNE_ORIGIN")?;
    let token = required_env("NASNE_API_TOKEN")?;
    let mut config = Config::new(&device_id, &origin, &token)?;
    if let Some(media) = std::env::var_os("NASNE_MEDIA_ORIGIN")
        && !media.is_empty()
    {
        config = config.with_media_origin(
            media
                .to_str()
                .ok_or("NASNE_MEDIA_ORIGIN must be valid Unicode")?,
        )?;
    }
    for (name, apply) in [
        (
            "NASNE_SCHEDULE_ORIGIN",
            Config::with_schedule_origin as fn(Config, &str) -> Result<Config, &'static str>,
        ),
        ("NASNE_API_WRITE_TOKEN", Config::with_write_token),
    ] {
        if let Some(value) = std::env::var_os(name)
            && !value.is_empty()
        {
            config = apply(
                config,
                value
                    .to_str()
                    .ok_or("optional API configuration must be valid Unicode")?,
            )?;
        }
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
