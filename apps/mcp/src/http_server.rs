//! Opt-in Streamable HTTP transport at `/mcp`.
//!
//! Requests are stateless: there are no MCP sessions to hijack, exhaust, or
//! lose on restart. TLS and user authentication belong to a proxy in front.

use std::{convert::Infallible, future::Future, net::SocketAddr, sync::Arc, time::Duration};

use http::{Request, Response, StatusCode, header};
use http_body_util::{BodyExt, Full, combinators::BoxBody};
use hyper::body::{Bytes, Incoming};
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    server::graceful::GracefulShutdown,
};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
};
use subtle::ConstantTimeEq;
use tokio::{net::TcpListener, sync::Semaphore};

use crate::{Config, NasneMcp, valid_token};

const MAX_BODY_BYTES: usize = 64 * 1024;
const MAX_CONNECTIONS: usize = 64;
const HEADER_TIMEOUT: Duration = Duration::from_secs(10);
/// Leaves time for Kubernetes' default 30-second termination period.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(20);

type HttpResponse = Response<BoxBody<Bytes, Infallible>>;

/// Validated listener settings; the token is never printable.
pub struct HttpConfig {
    address: SocketAddr,
    token: Option<String>,
    allowed_hosts: Vec<String>,
}

impl HttpConfig {
    /// `hosts` is a comma-separated list accepted in addition to loopback names.
    pub fn new(
        bind: &str,
        token: Option<&str>,
        hosts: &str,
        api: &Config,
    ) -> Result<Self, &'static str> {
        let address: SocketAddr = bind
            .parse()
            .map_err(|_| "NASNE_MCP_BIND must be an IP address and port")?;
        match token {
            Some(token) if !valid_token(token) => {
                return Err("NASNE_MCP_TOKEN must contain 32-128 ASCII bearer-token characters");
            }
            Some(token) if api.uses_credential(token) => {
                return Err("NASNE_MCP_TOKEN must differ from the API tokens");
            }
            None if !address.ip().is_loopback() => {
                return Err("NASNE_MCP_TOKEN must be set to listen beyond loopback");
            }
            _ => {}
        }
        let mut allowed_hosts: Vec<String> =
            ["localhost", "127.0.0.1", "::1"].map(Into::into).into();
        for host in hosts.split(',').map(str::trim).filter(|h| !h.is_empty()) {
            let authority: http::uri::Authority = host
                .parse()
                .map_err(|_| "NASNE_MCP_ALLOWED_HOSTS must list host[:port] names")?;
            if host.contains(['*', '@']) || authority.host().is_empty() {
                return Err("NASNE_MCP_ALLOWED_HOSTS must list host[:port] names");
            }
            allowed_hosts.push(host.into());
        }
        Ok(Self {
            address,
            token: token.map(Into::into),
            allowed_hosts,
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn requires_token(&self) -> bool {
        self.token.is_some()
    }
}

struct Endpoint {
    mcp: StreamableHttpService<NasneMcp, NeverSessionManager>,
    token: Option<String>,
}

impl Endpoint {
    async fn respond(&self, request: Request<Incoming>) -> HttpResponse {
        if request.uri().path() != "/mcp" {
            return status(StatusCode::NOT_FOUND);
        }
        if !self.authorized(request.headers()) {
            tracing::warn!("rejected an MCP request without the configured bearer token");
            let mut response = status(StatusCode::UNAUTHORIZED);
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                http::HeaderValue::from_static("Bearer"),
            );
            return response;
        }
        self.mcp.handle(request).await
    }

    fn authorized(&self, headers: &http::HeaderMap) -> bool {
        let Some(expected) = &self.token else {
            return true;
        };
        let mut values = headers.get_all(header::AUTHORIZATION).iter();
        let supplied = values
            .next()
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("Bearer"));
        values.next().is_none()
            && supplied.is_some_and(|(_, token)| token.as_bytes().ct_eq(expected.as_bytes()).into())
    }
}

fn status(code: StatusCode) -> HttpResponse {
    let mut response = Response::new(Full::new(Bytes::new()).boxed());
    *response.status_mut() = code;
    response
}

/// Serves until `shutdown` resolves, then lets open requests finish briefly.
pub async fn serve(
    listener: TcpListener,
    server: NasneMcp,
    config: HttpConfig,
    shutdown: impl Future<Output = ()>,
) {
    let mcp = StreamableHttpService::new(
        move || Ok(server.clone()),
        Arc::new(NeverSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true)
            .with_max_request_body_bytes(MAX_BODY_BYTES)
            .with_allowed_hosts(config.allowed_hosts)
            // Browsers send Origin; no web page is a supported client.
            .enforce_origin_validation(),
    );
    let endpoint = Arc::new(Endpoint {
        mcp,
        token: config.token,
    });
    let connections = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let graceful = GracefulShutdown::new();
    let mut http = hyper::server::conn::http1::Builder::new();
    http.timer(TokioTimer::new())
        .header_read_timeout(HEADER_TIMEOUT);

    tokio::pin!(shutdown);
    loop {
        let accept = async {
            let permit = connections.clone().acquire_owned().await;
            (permit, listener.accept().await)
        };
        let (permit, accepted) = tokio::select! {
            accepted = accept => accepted,
            () = &mut shutdown => break,
        };
        let stream = match accepted {
            Ok((stream, _)) => stream,
            Err(error) => {
                // For example, out of file descriptors; avoid a busy loop.
                tracing::warn!(kind = ?error.kind(), "accepting an HTTP connection failed");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let endpoint = endpoint.clone();
        let service = hyper::service::service_fn(move |request| {
            let endpoint = endpoint.clone();
            async move { Ok::<_, Infallible>(endpoint.respond(request).await) }
        });
        let connection = graceful.watch(http.serve_connection(TokioIo::new(stream), service));
        tokio::spawn(async move {
            let _permit = permit;
            // Client disconnects and malformed requests end only this connection.
            let _ = connection.await;
        });
    }
    drop(listener);
    if tokio::time::timeout(SHUTDOWN_TIMEOUT, graceful.shutdown())
        .await
        .is_err()
    {
        tracing::warn!("stopped with HTTP requests still open");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const API: &str = "synthetic-test-token-00000000000000";
    const WRITE: &str = "synthetic-write-token-0000000000000";
    const MCP: &str = "synthetic-mcp-token-000000000000000";

    fn config(bind: &str, token: Option<&str>, hosts: &str) -> Result<HttpConfig, &'static str> {
        let api = Config::new("http://127.0.0.1:8080", API)
            .unwrap()
            .with_write_token(WRITE)
            .unwrap();
        HttpConfig::new(bind, token, hosts, &api)
    }

    #[test]
    fn listening_beyond_loopback_requires_a_dedicated_token() {
        for bind in ["127.0.0.1:8000", "[::1]:8000"] {
            assert!(!config(bind, None, "").unwrap().requires_token());
        }
        for bind in ["0.0.0.0:8000", "[::]:8000", "192.0.2.1:8000"] {
            assert!(config(bind, None, "").is_err(), "{bind}");
            assert!(config(bind, Some(MCP), "").unwrap().requires_token());
        }
        for token in ["short", API, WRITE] {
            let error = config("127.0.0.1:8000", Some(token), "").err().unwrap();
            assert!(!error.contains(token));
        }
        for bind in ["", "8000", "localhost:8000"] {
            assert!(config(bind, Some(MCP), "").is_err(), "{bind}");
        }
    }

    #[test]
    fn allowed_hosts_extend_loopback_and_reject_wildcards() {
        let hosts = config("127.0.0.1:8000", None, " mcp.example.com, nasne-mcp:8000 ,")
            .unwrap()
            .allowed_hosts;
        assert_eq!(
            hosts,
            [
                "localhost",
                "127.0.0.1",
                "::1",
                "mcp.example.com",
                "nasne-mcp:8000"
            ]
        );
        for value in [
            "*",
            "*.example.com",
            "https://mcp.example.com",
            "a b",
            "u@h",
        ] {
            assert!(config("127.0.0.1:8000", None, value).is_err(), "{value}");
        }
    }
}
