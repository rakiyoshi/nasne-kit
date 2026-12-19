mod device;

use std::{sync::Arc, time::Duration};

use connectrpc::{
    ConnectError, ConnectRpcService, DeadlinePolicy, Limits, RequestContext, Response, Router,
    ServiceRequest, ServiceResult,
    interceptor::{Interceptor, RequestHead},
};
use nasne_proto::nasne::v1::{ConnectivityService, EchoRequest, EchoResponse};

use nasne_sdk::NasneClient;
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;

struct Connectivity;

#[allow(refining_impl_trait)]
impl ConnectivityService for Connectivity {
    async fn echo(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, EchoRequest>,
    ) -> ServiceResult<EchoResponse> {
        if request.text.len() > 1024 {
            return Err(ConnectError::invalid_argument(
                "text exceeds 1024 UTF-8 bytes",
            ));
        }
        Response::ok(EchoResponse {
            text: request.text.to_string(),
            ..Default::default()
        })
    }
}

/// Validated configuration; credentials and device origins are never printable.
pub struct Config {
    device_id: String,
    client: NasneClient,
    token: String,
    write_token: Option<String>,
}

impl Config {
    pub fn with_write_token(mut self, token: &str) -> Result<Self, &'static str> {
        if !(32..=128).contains(&token.len())
            || !token
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.~+/=".contains(&c))
            || bool::from(token.as_bytes().ct_eq(self.token.as_bytes()))
        {
            return Err("write token must be a distinct 32-128 character bearer token");
        }
        self.write_token = Some(token.into());
        Ok(self)
    }
    pub fn with_schedule_origin(mut self, origin: &str) -> Result<Self, &'static str> {
        self.client = self
            .client
            .with_schedule_origin(origin)
            .map_err(|_| "invalid server schedule origin")?;
        Ok(self)
    }

    pub fn with_media_origin(mut self, origin: &str) -> Result<Self, &'static str> {
        self.client = self
            .client
            .with_media_origin(origin)
            .map_err(|_| "invalid server media origin")?;
        Ok(self)
    }
    /// Construction validates configuration without contacting hardware.
    pub fn new(device_id: &str, origin: &str, token: &str) -> Result<Self, &'static str> {
        if !device::valid_device_id(device_id) {
            return Err(
                "device ID must contain 1-64 ASCII letters, digits, underscores or hyphens",
            );
        }
        if !(32..=128).contains(&token.len())
            || !token
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.~+/=".contains(&c))
        {
            return Err("API token must contain 32-128 ASCII bearer-token characters");
        }
        Ok(Self {
            device_id: device_id.into(),
            client: NasneClient::new(origin).map_err(|_| "invalid device HTTP origin")?,
            token: token.into(),
            write_token: None,
        })
    }
}

struct Access {
    read: String,
    write: Option<String>,
}

#[connectrpc::async_trait]
impl Interceptor for Access {
    async fn intercept_head(&self, head: &mut RequestHead<'_>) -> Result<(), ConnectError> {
        if head.path() == "/nasne.v1.ConnectivityService/Echo" {
            return Ok(());
        }
        let mut values = head.headers().get_all("authorization").iter();
        let supplied = values
            .next()
            .and_then(|value| value.to_str().ok())
            .and_then(|value| {
                value.split_once(' ').and_then(|(scheme, token)| {
                    scheme.eq_ignore_ascii_case("Bearer").then_some(token)
                })
            });
        let read = supplied.is_some_and(|t| bool::from(t.as_bytes().ct_eq(self.read.as_bytes())));
        let write = supplied.is_some_and(|t| {
            self.write
                .as_ref()
                .is_some_and(|w| bool::from(t.as_bytes().ct_eq(w.as_bytes())))
        });
        if values.next().is_some() || !(read || write) {
            return Err(ConnectError::unauthenticated("valid bearer token required"));
        }
        if matches!(
            head.path(),
            "/nasne.v1.ReservationService/CreateReservation"
                | "/nasne.v1.ReservationService/CancelReservation"
        ) {
            return if write {
                Ok(())
            } else {
                Err(ConnectError::permission_denied(
                    "a configured reservation write credential is required",
                ))
            };
        }
        // Read credentials never authorize mutations or unknown methods.
        if !matches!(
            head.path(),
            "/nasne.v1.DeviceService/ListDevices"
                | "/nasne.v1.DeviceService/GetDeviceStatus"
                | "/nasne.v1.StorageService/ListStorage"
                | "/nasne.v1.StorageService/GetStorageInfo"
                | "/nasne.v1.ProgramService/ListChannels"
                | "/nasne.v1.ProgramService/ListRecordings"
                | "/nasne.v1.ProgramService/ListReservations"
                | "/nasne.v1.ProgramService/GetProgramGuide"
        ) {
            return Err(ConnectError::permission_denied("method not allowed"));
        }
        Ok(())
    }
}

/// Device/Storage/Program RPCs plus the public, device-independent Echo probe.
/// The caller must limit access to the local host; remote deployment needs TLS.
pub fn service(config: Config) -> ConnectRpcService {
    let device = Arc::new(device::DeviceApi {
        id: config.device_id,
        client: config.client,
        requests: Semaphore::new(4),
        writes: Arc::new(device::reservations::WriteState::new(
            config.write_token.is_some(),
        )),
    });
    ConnectRpcService::new(
        Router::new()
            .add_service(Arc::new(Connectivity))
            .add_service::<_, nasne_proto::nasne::v1::DeviceServiceRegisterMarker>(device.clone())
            .add_service::<_, nasne_proto::nasne::v1::StorageServiceRegisterMarker>(device.clone())
            .add_service::<_, nasne_proto::nasne::v1::ProgramServiceRegisterMarker>(device.clone())
            .add_service::<_, nasne_proto::nasne::v1::ReservationServiceRegisterMarker>(device),
    )
    .with_limits(
        Limits::default()
            .with_max_request_body_size(16 * 1024)
            .with_max_message_size(4 * 1024 * 1024),
    )
    .with_deadline_policy(
        DeadlinePolicy::new()
            .with_default_timeout(Duration::from_secs(10))
            .with_max(Duration::from_secs(30)),
    )
    .with_interceptor(Access {
        read: config.token,
        write: config.write_token,
    })
}
