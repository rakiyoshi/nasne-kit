//! Opt-in reservation tools, offered only with a separate write credential.

use connectrpc::{ConnectError, ErrorCode, client::HttpClient};
use nasne_proto::nasne::v1::{
    CancelReservationRequest, CreateReservationRequest, ReservationServiceClient,
};
use rmcp::{Json, handler::server::wrapper::Parameters, tool, tool_router};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{NasneMcp, ToolError, programs::parse_time};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateArgs {
    /// Configured device ID that records the program (1-64 ASCII letters,
    /// digits, underscores or hyphens). Omit it when the API has exactly one
    /// configured device.
    #[serde(default)]
    pub device_id: Option<String>,
    /// Copy this and the remaining fields unchanged from one `get_program_guide`
    /// program. 2 = terrestrial, 3 = BS, 4 = CS.
    pub broadcasting_type: u32,
    pub network_id: u32,
    pub transport_stream_id: u32,
    pub service_id: u32,
    pub event_id: u32,
    /// Program start as RFC 3339 with an offset. It must be in the future.
    pub start_time: String,
    pub duration_seconds: u32,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CancelArgs {
    /// Configured device ID that holds the reservation (1-64 ASCII letters,
    /// digits, underscores or hyphens). Omit it when the API has exactly one
    /// configured device.
    #[serde(default)]
    pub device_id: Option<String>,
    /// The `id` of one `list_reservations` entry. Copy the remaining fields
    /// unchanged from the same entry; the API compares them with the device.
    pub reservation_id: String,
    /// 2 = terrestrial, 3 = BS, 4 = CS.
    pub broadcasting_type: u32,
    pub service_id: u32,
    pub event_id: u32,
    /// Program start as RFC 3339 with an offset. It must be in the future.
    pub start_time: String,
    pub duration_seconds: u32,
}

/// A change that the API confirmed by reading the device back.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ReservationChange {
    pub device_id: String,
    pub reservation_id: String,
}

/// Maps a write failure. Codes that the API can return after dispatch, and any
/// transport failure, are reported as an unknown outcome instead of a failure.
fn write_error(method: &'static str, error: ConnectError) -> ToolError {
    let (code, message) = match error.code {
        ErrorCode::InvalidArgument => (
            "invalid_argument",
            "the API rejected the reservation fields",
        ),
        ErrorCode::NotFound => (
            "not_found",
            "the device, channel, or reservation is no longer available",
        ),
        ErrorCode::AlreadyExists => ("already_exists", "the program is already reserved"),
        ErrorCode::FailedPrecondition => (
            "failed_precondition",
            "the program or reservation changed, started, conflicts with another reservation, \
             is not a one-off reservation, or was rejected by the device",
        ),
        ErrorCode::ResourceExhausted => (
            "resource_exhausted",
            "the API is busy with another write or reached a limit",
        ),
        ErrorCode::DataLoss => (
            "data_loss",
            "the device data needed to check this change is invalid",
        ),
        ErrorCode::Unauthenticated => (
            "unauthenticated",
            "the API rejected the MCP server's write credential or has writes disabled",
        ),
        ErrorCode::PermissionDenied => (
            "permission_denied",
            "reservation writes are disabled on the API",
        ),
        _ => {
            tracing::warn!(method, code = ?error.code, "reservation outcome unknown");
            return "the outcome is unknown and the change may have been applied; \
                    do not repeat it before checking list_reservations"
                .into();
        }
    };
    tracing::warn!(method, code, "reservation change rejected");
    format!("{message} ({code}); no change was made, read the current state before trying again")
}

#[tool_router(router = reservation_router, vis = "pub(crate)")]
impl NasneMcp {
    fn writer(&self) -> Result<&ReservationServiceClient<HttpClient>, ToolError> {
        self.reservations
            .as_ref()
            .ok_or_else(|| "reservation writes are disabled on this MCP server".into())
    }

    /// Reserve one future program from `get_program_guide` as a one-time
    /// recording (DR quality, internal HDD). This changes the device: call it
    /// only when the user asked to record this program. The API checks the
    /// guide, duplicates, and conflicts first, and success means the new
    /// reservation was read back. If the outcome is unknown, check
    /// `list_reservations` instead of calling this again.
    #[tool(annotations(
        title = "Create nasne reservation",
        read_only_hint = false,
        destructive_hint = false,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    pub async fn create_reservation(
        &self,
        Parameters(args): Parameters<CreateArgs>,
    ) -> Result<Json<ReservationChange>, ToolError> {
        let writer = self.writer()?;
        let start_time = parse_time("start_time", &args.start_time)?;
        let device_id = self.resolve_device(args.device_id).await?;
        let response = writer
            .create_reservation(CreateReservationRequest {
                device_id: device_id.clone(),
                operation_id: operation_id(),
                broadcasting_type: args.broadcasting_type,
                network_id: Some(args.network_id),
                transport_stream_id: Some(args.transport_stream_id),
                service_id: Some(args.service_id),
                event_id: Some(args.event_id),
                start_time: Some(start_time),
                duration_seconds: Some(args.duration_seconds),
                ..Default::default()
            })
            .await
            .map_err(|e| write_error("CreateReservation", e))?
            .into_owned();
        tracing::info!("create_reservation confirmed");
        Ok(Json(ReservationChange {
            device_id,
            reservation_id: response.reservation_id,
        }))
    }

    /// Cancel one future one-off reservation from `list_reservations`. This
    /// removes it from the device: call it only when the user asked to cancel
    /// this reservation. Recurring and active reservations are rejected.
    /// Success means the reservation was confirmed absent. If the outcome is
    /// unknown, check `list_reservations` instead of calling this again.
    #[tool(annotations(
        title = "Cancel nasne reservation",
        read_only_hint = false,
        destructive_hint = true,
        idempotent_hint = false,
        open_world_hint = false
    ))]
    pub async fn cancel_reservation(
        &self,
        Parameters(args): Parameters<CancelArgs>,
    ) -> Result<Json<ReservationChange>, ToolError> {
        let writer = self.writer()?;
        let start_time = parse_time("start_time", &args.start_time)?;
        let device_id = self.resolve_device(args.device_id).await?;
        let response = writer
            .cancel_reservation(CancelReservationRequest {
                device_id: device_id.clone(),
                operation_id: operation_id(),
                reservation_id: args.reservation_id,
                expected_start_time: Some(start_time),
                expected_service_id: Some(args.service_id),
                expected_event_id: Some(args.event_id),
                expected_broadcasting_type: Some(args.broadcasting_type),
                expected_duration_seconds: Some(args.duration_seconds),
                ..Default::default()
            })
            .await
            .map_err(|e| write_error("CancelReservation", e))?
            .into_owned();
        tracing::info!("cancel_reservation confirmed");
        Ok(Json(ReservationChange {
            device_id,
            reservation_id: response.reservation_id,
        }))
    }
}

/// A fresh random ID per tool call; the adapter never resends a write itself.
fn operation_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_write_failures_are_unknown_and_hide_details() {
        for error in [
            ConnectError::aborted("private"),
            ConnectError::unavailable("private"),
            ConnectError::deadline_exceeded("private"),
            ConnectError::internal("private"),
        ] {
            let text = write_error("CreateReservation", error);
            assert!(text.contains("outcome is unknown"), "{text}");
            assert!(!text.contains("private"));
        }
        let text = write_error(
            "CreateReservation",
            ConnectError::failed_precondition("private"),
        );
        assert!(text.contains("no change was made"), "{text}");
        assert!(!text.contains("private"));
    }
}
