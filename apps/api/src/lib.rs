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

/// Maximum number of configured devices. Each device has its own request budget.
pub const MAX_DEVICES: usize = 16;

/// One validated device: a stable public ID and its private SDK origins.
pub struct DeviceConfig {
    id: String,
    client: NasneClient,
}

impl DeviceConfig {
    /// Construction validates configuration without contacting hardware.
    pub fn new(id: &str, origin: &str) -> Result<Self, &'static str> {
        if !device::valid_device_id(id) {
            return Err(
                "device ID must contain 1-64 ASCII letters, digits, underscores or hyphens",
            );
        }
        Ok(Self {
            id: id.into(),
            client: NasneClient::new(origin).map_err(|_| "invalid device HTTP origin")?,
        })
    }

    pub fn with_media_origin(mut self, origin: &str) -> Result<Self, &'static str> {
        self.client = self
            .client
            .with_media_origin(origin)
            .map_err(|_| "invalid server media origin")?;
        Ok(self)
    }

    pub fn with_schedule_origin(mut self, origin: &str) -> Result<Self, &'static str> {
        self.client = self
            .client
            .with_schedule_origin(origin)
            .map_err(|_| "invalid server schedule origin")?;
        Ok(self)
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceEntry {
    id: String,
    origin: String,
    #[serde(default)]
    media_origin: Option<String>,
    #[serde(default)]
    schedule_origin: Option<String>,
}

/// Parses a JSON array of `{"id", "origin", "media_origin"?, "schedule_origin"?}`
/// objects. Errors are fixed messages that never echo the supplied values.
pub fn devices_from_json(json: &str) -> Result<Vec<DeviceConfig>, &'static str> {
    let entries: Vec<DeviceEntry> = serde_json::from_str(json).map_err(|_| {
        "NASNE_DEVICES must be a JSON array of objects with id, origin and optional media_origin/schedule_origin strings"
    })?;
    entries
        .into_iter()
        .map(|entry| {
            let mut device = DeviceConfig::new(&entry.id, &entry.origin)?;
            if let Some(origin) = entry.media_origin.filter(|o| !o.is_empty()) {
                device = device.with_media_origin(&origin)?;
            }
            if let Some(origin) = entry.schedule_origin.filter(|o| !o.is_empty()) {
                device = device.with_schedule_origin(&origin)?;
            }
            Ok(device)
        })
        .collect()
}

/// Validated configuration; credentials and device origins are never printable.
pub struct Config {
    devices: Vec<DeviceConfig>,
    token: String,
    write_token: Option<String>,
}

fn valid_token(token: &str) -> bool {
    (32..=128).contains(&token.len())
        && token
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.~+/=".contains(&c))
}

impl Config {
    pub fn with_write_token(mut self, token: &str) -> Result<Self, &'static str> {
        if !valid_token(token) || bool::from(token.as_bytes().ct_eq(self.token.as_bytes())) {
            return Err("write token must be a distinct 32-128 character bearer token");
        }
        self.write_token = Some(token.into());
        Ok(self)
    }

    /// Overrides the schedule origin of the most recently added device.
    pub fn with_schedule_origin(mut self, origin: &str) -> Result<Self, &'static str> {
        let device = self.devices.pop().ok_or("no device is configured")?;
        self.devices.push(device.with_schedule_origin(origin)?);
        Ok(self)
    }

    /// Overrides the media origin of the most recently added device.
    pub fn with_media_origin(mut self, origin: &str) -> Result<Self, &'static str> {
        let device = self.devices.pop().ok_or("no device is configured")?;
        self.devices.push(device.with_media_origin(origin)?);
        Ok(self)
    }

    /// Single-device configuration. Construction never contacts hardware.
    pub fn new(device_id: &str, origin: &str, token: &str) -> Result<Self, &'static str> {
        Self::from_devices(vec![DeviceConfig::new(device_id, origin)?], token)
    }

    /// Configuration for 1-16 devices with unique IDs, listed in the given order.
    pub fn from_devices(devices: Vec<DeviceConfig>, token: &str) -> Result<Self, &'static str> {
        if !valid_token(token) {
            return Err("API token must contain 32-128 ASCII bearer-token characters");
        }
        let mut config = Self {
            devices: Vec::new(),
            token: token.into(),
            write_token: None,
        };
        if devices.is_empty() {
            return Err("at least one device must be configured");
        }
        for device in devices {
            config = config.with_device(device)?;
        }
        Ok(config)
    }

    /// Adds another device. IDs must be unique; at most 16 devices are accepted.
    pub fn with_device(mut self, device: DeviceConfig) -> Result<Self, &'static str> {
        if self.devices.len() >= MAX_DEVICES {
            return Err("at most 16 devices can be configured");
        }
        if self.devices.iter().any(|d| d.id == device.id) {
            return Err("device IDs must be unique");
        }
        self.devices.push(device);
        Ok(self)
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

/// Device/Storage/Program/Reservation RPCs for every configured device, plus the public, device-independent Echo probe.
/// The caller must limit access to the local host; remote deployment needs TLS.
pub fn service(config: Config) -> ConnectRpcService {
    let writes = config.write_token.is_some();
    let device = Arc::new(device::DeviceApi {
        devices: config
            .devices
            .into_iter()
            .map(|d| device::Configured {
                id: d.id,
                client: d.client,
                requests: Semaphore::new(4),
                writes: Arc::new(device::reservations::WriteState::new(writes)),
            })
            .collect(),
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
