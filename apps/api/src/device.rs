use connectrpc::{ConnectError, RequestContext, Response, ServiceRequest, ServiceResult};
use nasne_proto::nasne::v1::*;
use nasne_sdk::NasneClient;
use tokio::sync::{Semaphore, SemaphorePermit};

mod programs;
pub(crate) mod reservations;
mod search;

/// One configured device. Cloned SDK clients share their request queue.
pub(crate) struct Configured {
    pub id: String,
    pub client: NasneClient,
    pub requests: Semaphore,
    pub guide_cache: programs::GuideCache,
    pub writes: std::sync::Arc<reservations::WriteState>,
}

/// All configured devices, in configuration order. Each device has its own
/// SDK request queue, read admission budget, and reservation write state.
pub(crate) struct DeviceApi {
    pub devices: Vec<Configured>,
}

pub(crate) fn valid_device_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

impl DeviceApi {
    fn resolve(&self, id: &str) -> Result<(&Configured, SemaphorePermit<'_>), ConnectError> {
        if !valid_device_id(id) {
            return Err(ConnectError::invalid_argument("invalid device_id"));
        }
        let device = self
            .devices
            .iter()
            .find(|device| device.id == id)
            .ok_or_else(|| ConnectError::not_found("device not found"))?;
        let permit = device.requests.try_acquire().map_err(|_| {
            ConnectError::resource_exhausted("too many device requests; try again later")
        })?;
        Ok((device, permit))
    }
}

#[allow(refining_impl_trait)]
impl DeviceService for DeviceApi {
    async fn list_devices(
        &self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, ListDevicesRequest>,
    ) -> ServiceResult<ListDevicesResponse> {
        Response::ok(ListDevicesResponse {
            devices: self
                .devices
                .iter()
                .map(|device| Device {
                    id: device.id.clone(),
                    reservation_writes_enabled: device.writes.enabled,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
    }

    async fn get_device_status(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, GetDeviceStatusRequest>,
    ) -> ServiceResult<GetDeviceStatusResponse> {
        let (device, _permit) = self.resolve(request.device_id)?;
        let name = device.client.get_device_name().await.map_err(sdk_error)?;
        check_name(&name)?;
        let status = device.client.get_device_status().await.map_err(sdk_error)?;
        Response::ok(GetDeviceStatusResponse {
            device_id: device.id.clone(),
            name,
            tuning_status: status
                .tuning_status
                .map(|status| TuningStatus {
                    status: status.status,
                    network_id: status.network_id,
                    transport_stream_id: status.transport_stream_id,
                    service_id: status.service_id,
                    ..Default::default()
                })
                .into(),
            ..Default::default()
        })
    }
}

#[allow(refining_impl_trait)]
impl StorageService for DeviceApi {
    async fn list_storage(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, ListStorageRequest>,
    ) -> ServiceResult<ListStorageResponse> {
        let (device, _permit) = self.resolve(request.device_id)?;
        let disks = device.client.list_hdds().await.map_err(sdk_error)?;
        if disks.len() > 64 {
            return Err(ConnectError::resource_exhausted(
                "device lists more than 64 disks",
            ));
        }
        Response::ok(ListStorageResponse {
            device_id: device.id.clone(),
            storage: disks
                .into_iter()
                .map(|disk| Storage {
                    id: disk.id,
                    internal_flag: disk.internal_flag,
                    mount_status: disk.mount_status,
                    register_flag: disk.register_flag,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
    }

    async fn get_storage_info(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, GetStorageInfoRequest>,
    ) -> ServiceResult<GetStorageInfoResponse> {
        let (device, _permit) = self.resolve(request.device_id)?;
        let id = request
            .storage_id
            .ok_or_else(|| ConnectError::invalid_argument("storage_id is required"))?;
        let info = device
            .client
            .get_storage_info(id)
            .await
            .map_err(sdk_error)?;
        if let Some(name) = &info.name {
            check_name(name)?;
        }
        Response::ok(GetStorageInfoResponse {
            device_id: device.id.clone(),
            storage: Some(StorageInfo {
                id: info.id,
                name: info.name,
                total_bytes: info.total_bytes,
                used_bytes: info.used_bytes,
                free_bytes: info.free_bytes,
                ..Default::default()
            })
            .into(),
            ..Default::default()
        })
    }
}

fn check_name(name: &str) -> Result<(), ConnectError> {
    if name.len() > 1024 {
        Err(ConnectError::resource_exhausted(
            "device name exceeds 1024 UTF-8 bytes",
        ))
    } else {
        Ok(())
    }
}

fn sdk_error(error: nasne_sdk::Error) -> ConnectError {
    use nasne_sdk::Error;
    match error {
        Error::Timeout => ConnectError::deadline_exceeded("device request timed out"),
        Error::Transport | Error::HttpStatus(_) => ConnectError::unavailable("device unavailable"),
        Error::Device(_) => ConnectError::failed_precondition("device rejected the read operation"),
        Error::ResponseTooLarge => {
            ConnectError::resource_exhausted("device response exceeds the size limit")
        }
        Error::InvalidResponse(_) => ConnectError::data_loss("invalid device response"),
        Error::InvalidConfiguration(_) => {
            ConnectError::internal("invalid server device configuration")
        }
    }
}
