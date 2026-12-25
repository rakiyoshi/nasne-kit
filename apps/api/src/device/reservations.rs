use super::*;
use nasne_sdk::{NasneClient, Recurrence, ReservationCandidate};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Semaphore, watch};

const WEEK: i64 = 7 * 86400;

type ResultId = Result<String, ConnectError>;
#[derive(Clone, PartialEq, Eq)]
enum Command {
    Create(ReservationCandidate, Recurrence),
    Cancel {
        id: String,
        start: i64,
        band: u32,
        service: u16,
        event: Option<u32>,
        duration: u32,
        recurrence: Recurrence,
    },
}
struct Entry {
    command: Command,
    result: watch::Receiver<Option<ResultId>>,
}
pub(crate) struct WriteState {
    pub enabled: bool,
    entries: Mutex<HashMap<String, Entry>>,
    active: Arc<Semaphore>,
}
impl WriteState {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            entries: Mutex::new(HashMap::new()),
            active: Arc::new(Semaphore::new(1)),
        }
    }

    async fn run(&self, client: NasneClient, operation: &str, command: Command) -> ResultId {
        if !self.enabled {
            return Err(ConnectError::permission_denied(
                "reservation writes are disabled",
            ));
        }
        if !(32..=64).contains(&operation.len())
            || !operation
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            return Err(ConnectError::invalid_argument(
                "a random operation_id of 32-64 ASCII letters, digits or hyphens is required",
            ));
        }
        let mut receiver = {
            let mut entries = self.entries.lock().unwrap();
            if let Some(entry) = entries.get(operation) {
                if entry.command != command {
                    return Err(ConnectError::already_exists(
                        "operation_id was used with a different request",
                    ));
                }
                entry.result.clone()
            } else {
                // Keep outcomes for the process lifetime; never evict a key and resend it.
                if entries.len() >= 4096 {
                    return Err(ConnectError::resource_exhausted(
                        "write history is full; review reservations before restarting the API",
                    ));
                }
                let permit = self.active.clone().try_acquire_owned().map_err(|_| {
                    ConnectError::resource_exhausted("another reservation write is in progress")
                })?;
                let (sender, receiver) = watch::channel(None);
                entries.insert(
                    operation.into(),
                    Entry {
                        command: command.clone(),
                        result: receiver.clone(),
                    },
                );
                // Finish read-back even if a browser disconnects or its RPC deadline expires.
                tokio::spawn(async move {
                    let _permit = permit;
                    let action = if matches!(command, Command::Create(..)) {
                        "create"
                    } else {
                        "cancel"
                    };
                    let result =
                        tokio::time::timeout(Duration::from_secs(25), execute(&client, command))
                            .await
                            .unwrap_or_else(|_| Err(unknown()));
                    let outcome = match &result {
                        Ok(_) => "confirmed",
                        Err(e) if e.code == connectrpc::ErrorCode::Aborted => "unknown",
                        Err(_) => "rejected",
                    };
                    eprintln!("reservation_write action={action} outcome={outcome}");
                    let _ = sender.send(Some(result));
                });
                receiver
            }
        };
        loop {
            if let Some(result) = receiver.borrow().clone() {
                return result;
            }
            receiver.changed().await.map_err(|_| unknown())?;
        }
    }
}
fn checked(stage: &str, error: nasne_sdk::Error) -> ConnectError {
    eprintln!("reservation_write stage={stage} error={error}");
    sdk_error(error)
}
fn unknown() -> ConnectError {
    ConnectError::aborted(
        "write outcome unknown; refresh reservations before any new attempt; do not blindly retry",
    )
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn present16(value: Option<u32>) -> Result<u16, ConnectError> {
    value
        .and_then(|v| u16::try_from(v).ok())
        .ok_or_else(|| ConnectError::invalid_argument("a 16-bit program identifier is required"))
}
/// Accepts only the rules that writes support; unspecified means one-off.
fn writable(value: Option<ReservationRecurrence>) -> Result<Recurrence, ConnectError> {
    match value {
        Some(ReservationRecurrence::Unspecified | ReservationRecurrence::Once) => {
            Ok(Recurrence::Once)
        }
        Some(ReservationRecurrence::Weekly) => Ok(Recurrence::Weekly),
        _ => Err(ConnectError::invalid_argument(
            "recurrence must be one-off or weekly",
        )),
    }
}
async fn execute(client: &NasneClient, command: Command) -> ResultId {
    match command {
        Command::Create(candidate, recurrence) => {
            if candidate.start_time <= now() {
                return Err(ConnectError::failed_precondition(
                    "only future programs can be reserved",
                ));
            }
            let channels = client
                .list_channels(candidate.broadcasting_type)
                .await
                .map_err(|e| checked("channels", e))?;
            let selected: Vec<_> = channels
                .into_iter()
                .filter(|ch| {
                    ch.key()
                        == (
                            candidate.network_id,
                            candidate.transport_stream_id,
                            candidate.service_id,
                        )
                })
                .collect();
            if selected.len() != 1 {
                return Err(ConnectError::not_found("program channel is not available"));
            }
            let guide = client
                .get_program_guide(&selected)
                .await
                .map_err(|e| checked("guide", e))?;
            if !guide.iter().any(|p| {
                p.event_id == Some(candidate.event_id)
                    && p.start_time == Some(candidate.start_time)
                    && p.duration_seconds == Some(candidate.duration_seconds)
            }) {
                return Err(ConnectError::failed_precondition(
                    "program changed; refresh the guide before reserving",
                ));
            }
            let before = client
                .reservation_snapshot()
                .await
                .map_err(|e| checked("snapshot_before", e))?;
            if before.iter().filter_map(|r| r.program.as_ref()).any(|p| {
                p.broadcasting_type == candidate.broadcasting_type
                    && p.service_id == candidate.service_id
                    && p.event_id == candidate.event_id
            }) {
                return Err(ConnectError::already_exists(
                    "the program is already reserved",
                ));
            }
            let condition_id = recurrence.condition_id(candidate.start_time);
            // A series lists only its next target, so also match its weekly slot.
            if recurrence == Recurrence::Weekly
                && before.iter().any(|r| {
                    r.condition_id == condition_id
                        && r.broadcasting_type == candidate.broadcasting_type
                        && r.service_id == candidate.service_id
                        && (r.start_time - candidate.start_time) % WEEK == 0
                })
            {
                return Err(ConnectError::already_exists(
                    "the weekly slot is already reserved",
                ));
            }
            if client
                .reservation_has_conflicts(&candidate, recurrence)
                .await
                .map_err(|e| checked("conflicts", e))?
            {
                return Err(ConnectError::failed_precondition(
                    "the device reports a reservation conflict",
                ));
            }
            if candidate.start_time <= now() {
                return Err(ConnectError::failed_precondition(
                    "program has already started",
                ));
            }
            let result = client.create_reservation(&candidate, recurrence).await;
            let returned = match result {
                Ok(id) => Some(id),
                Err(nasne_sdk::Error::Device(_)) => {
                    return Err(ConnectError::failed_precondition(
                        "device rejected the reservation write",
                    ));
                }
                Err(_) => None,
            };
            let after = client.reservation_snapshot().await.map_err(|_| unknown())?;
            let matching: Vec<_> = after
                .iter()
                .filter(|r| {
                    !before.iter().any(|old| old.id == r.id)
                        && r.program.as_ref() == Some(&candidate)
                        && r.condition_id == condition_id
                        && r.quality == 100
                        && r.destination == "HDD"
                        && returned.as_ref().is_none_or(|id| &r.id == id)
                })
                .collect();
            if matching.len() != 1 {
                return Err(unknown());
            }
            Ok(matching[0].id.clone())
        }
        Command::Cancel {
            id,
            start,
            band,
            service,
            event,
            duration,
            recurrence,
        } => {
            let before = client
                .reservation_snapshot()
                .await
                .map_err(|e| checked("snapshot_before", e))?;
            let current = before
                .iter()
                .find(|r| r.id == id)
                .ok_or_else(|| ConnectError::not_found("reservation is no longer listed"))?;
            // An unrecognized rule matches nothing: it may be a series.
            if Recurrence::from_condition_id(&current.condition_id) != Some(recurrence) {
                return Err(ConnectError::failed_precondition(
                    "reservation recurrence does not match the request",
                ));
            }
            // A series without a current target program may have no identity.
            if current.program.is_none() && recurrence != Recurrence::Weekly {
                return Err(ConnectError::failed_precondition(
                    "reservation program identity is unavailable; cancellation was not sent",
                ));
            }
            if current.start_time != start
                || current.broadcasting_type != band
                || current.service_id != service
                || current.duration_seconds != duration
                || current
                    .program
                    .as_ref()
                    .is_some_and(|p| Some(p.event_id) != event)
            {
                return Err(ConnectError::failed_precondition(
                    "reservation changed; refresh before cancelling",
                ));
            }
            // A series whose target was not found can stay listed after its slot ended.
            let ended = start + i64::from(duration) <= now();
            let inactive = start > now() || (recurrence == Recurrence::Weekly && ended);
            if current.recording != Some(false) || !inactive {
                return Err(ConnectError::failed_precondition(
                    "active or past reservations cannot be cancelled",
                ));
            }
            // A lost write response still needs read-back; no second delete is sent.
            let result = client.cancel_reservation(&id).await;
            if matches!(&result, Err(nasne_sdk::Error::Device(_))) {
                return Err(ConnectError::failed_precondition(
                    "device rejected the reservation write",
                ));
            }
            let after = client.reservation_snapshot().await.map_err(|_| unknown())?;
            if after.iter().any(|r| r.id == id) {
                return Err(unknown());
            }
            Ok(id)
        }
    }
}

#[allow(refining_impl_trait)]
impl ReservationService for DeviceApi {
    async fn create_reservation(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, CreateReservationRequest>,
    ) -> ServiceResult<CreateReservationResponse> {
        let (device, _permit) = self.resolve(request.device_id)?;
        let candidate = ReservationCandidate {
            broadcasting_type: request.broadcasting_type,
            network_id: present16(request.network_id)?,
            transport_stream_id: present16(request.transport_stream_id)?,
            service_id: present16(request.service_id)?,
            event_id: u32::from(present16(request.event_id)?),
            start_time: request
                .start_time
                .ok_or_else(|| ConnectError::invalid_argument("start_time is required"))?,
            duration_seconds: request
                .duration_seconds
                .ok_or_else(|| ConnectError::invalid_argument("duration_seconds is required"))?,
        };
        candidate
            .validate()
            .map_err(|_| ConnectError::invalid_argument("invalid reservation program"))?;
        let recurrence = writable(request.recurrence.as_known())?;
        let id = device
            .writes
            .run(
                device.client.clone(),
                request.operation_id,
                Command::Create(candidate, recurrence),
            )
            .await?;
        Response::ok(CreateReservationResponse {
            reservation_id: id,
            recurrence: match recurrence {
                Recurrence::Weekly => ReservationRecurrence::Weekly,
                _ => ReservationRecurrence::Once,
            }
            .into(),
            ..Default::default()
        })
    }
    async fn cancel_reservation(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, CancelReservationRequest>,
    ) -> ServiceResult<CancelReservationResponse> {
        let (device, _permit) = self.resolve(request.device_id)?;
        if !nasne_sdk::valid_reservation_id(request.reservation_id) {
            return Err(ConnectError::invalid_argument("invalid reservation_id"));
        }
        if request
            .expected_start_time
            .is_some_and(|v| !(0..=253402214399).contains(&v))
            || request.expected_duration_seconds.is_some_and(|v| v > 86400)
        {
            return Err(ConnectError::invalid_argument(
                "invalid expected reservation time or duration",
            ));
        }
        let recurrence = writable(request.expected_recurrence.as_known())?;
        let event = match (recurrence, request.expected_event_id) {
            // Without a current target, a series can list 65536 or no event ID.
            (Recurrence::Weekly, None | Some(65536)) => request.expected_event_id,
            (_, value) => Some(u32::from(present16(value)?)),
        };
        let command = Command::Cancel {
            id: request.reservation_id.to_owned(),
            start: request
                .expected_start_time
                .ok_or_else(|| ConnectError::invalid_argument("expected_start_time is required"))?,
            band: request
                .expected_broadcasting_type
                .filter(|v| (2..=4).contains(v))
                .ok_or_else(|| {
                    ConnectError::invalid_argument("expected_broadcasting_type is required")
                })?,
            service: present16(request.expected_service_id)?,
            event,
            duration: request.expected_duration_seconds.ok_or_else(|| {
                ConnectError::invalid_argument("expected_duration_seconds is required")
            })?,
            recurrence,
        };
        let id = device
            .writes
            .run(device.client.clone(), request.operation_id, command)
            .await?;
        Response::ok(CancelReservationResponse {
            reservation_id: id,
            ..Default::default()
        })
    }
}
