//! Reservation tools: opt-in discovery, confirmed changes, and outcomes that
//! must not be repeated. Only synthetic loopback devices are contacted.

mod common;

use std::sync::{Arc, Mutex};

use common::*;
use connectrpc::{
    ConnectError, ConnectRpcService, RequestContext, Response, Router, Server, ServiceRequest,
    ServiceResult,
};
use nasne_mcp::Config;
use nasne_proto::nasne::v1::*;
use rmcp::{RoleClient, service::RunningService};
use serde_json::{Value, json};

const WRITE: &str = "synthetic-write-token-0000000000000";
const ID: &str = "18446744073709551615";

async fn writer(api_origin: &str) -> RunningService<RoleClient, ()> {
    let config = Config::new(api_origin, TOKEN)
        .unwrap()
        .with_write_token(WRITE)
        .unwrap();
    connect_with(config).await
}

async fn device_api(mock: &Mock, writes: bool) -> Api {
    let mut config = nasne_api::Config::new("synthetic", &mock.origin, TOKEN)
        .unwrap()
        .with_schedule_origin(&mock.origin)
        .unwrap();
    if writes {
        config = config.with_write_token(WRITE).unwrap();
    }
    Api::serve(config).await
}

fn soap(action: &str, inner: &str) -> (u16, Vec<u8>) {
    let body = format!(
        "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body><u:{action}Response xmlns:u=\"urn:schemas-xsrs-org:service:X_ScheduledRecording:2\">{inner}</u:{action}Response></s:Body></s:Envelope>"
    );
    (200, body.into_bytes())
}

fn snapshot(listed: bool) -> (u16, Vec<u8>) {
    let item = if listed {
        format!(
            "<item id=\"{ID}\"><scheduledStartDateTime>2100-01-01T09:00:00+09:00</scheduledStartDateTime><scheduledDuration>1800</scheduledDuration><scheduledConditionID>1</scheduledConditionID><scheduledChannelID broadcastingType=\"2\" channelType=\"2\">0x65</scheduledChannelID><desiredMatchingID type=\"SI_PROGRAMID\">0x66,0xc,0x65,0x123</desiredMatchingID><recordingFlag>0</recordingFlag><desiredQualityMode>100</desiredQualityMode><recordDestinationID>HDD</recordDestinationID></item>"
        )
    } else {
        String::new()
    };
    let list = format!("<xsrs xmlns=\"urn:schemas-xsrs-org:metadata-1-0/x_srs/\">{item}</xsrs>")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let count = u8::from(listed);
    soap(
        "X_GetRecordScheduleList",
        &format!(
            "<Result>{list}</Result><NumberReturned>{count}</NumberReturned><TotalMatches>{count}</TotalMatches><UpdateID>0</UpdateID>"
        ),
    )
}

fn cancel() -> Value {
    json!({
        "reservation_id": ID,
        "broadcasting_type": 2,
        "service_id": 101,
        "event_id": 291,
        "start_time": "2100-01-01T09:00:00+09:00",
        "duration_seconds": 1800
    })
}

fn create() -> Value {
    json!({
        "device_id": "synthetic",
        "broadcasting_type": 2,
        "network_id": 102,
        "transport_stream_id": 12,
        "service_id": 101,
        "event_id": 291,
        "start_time": "2100-01-01T09:00:00+09:00",
        "duration_seconds": 1800
    })
}

#[tokio::test]
async fn offers_reservation_tools_only_with_a_write_credential() {
    let mock = Mock::start(vec![]).await;
    let api = device_api(&mock, true).await;

    let reader = connect(&api.origin, TOKEN).await;
    for (tool, arguments) in [
        ("create_reservation", create()),
        ("cancel_reservation", cancel()),
    ] {
        assert!(call(&reader, tool, arguments).await.is_err(), "{tool}");
    }

    let client = writer(&api.origin).await;
    let tools = client.list_all_tools().await.unwrap();
    assert_eq!(tools.len(), 10);
    for (name, destructive) in [("create_reservation", false), ("cancel_reservation", true)] {
        let tool = tools.iter().find(|tool| tool.name == name).unwrap();
        let annotations = tool.annotations.as_ref().unwrap();
        assert_eq!(annotations.read_only_hint, Some(false));
        assert_eq!(annotations.destructive_hint, Some(destructive));
        assert_eq!(annotations.idempotent_hint, Some(false));
        assert!(tool.output_schema.is_some());
        let schema = Value::Object((*tool.input_schema).clone());
        assert_eq!(schema["additionalProperties"], json!(false));
        let required = schema["required"].as_array().unwrap();
        // Everything else must be stated explicitly. A series may have no event.
        let mut optional = vec!["device_id", "recurrence"];
        if name == "cancel_reservation" {
            optional.push("event_id");
        }
        assert_eq!(
            required.len() + optional.len(),
            schema["properties"].as_object().unwrap().len()
        );
        assert!(
            optional
                .iter()
                .all(|field| !required.contains(&json!(field)))
        );
    }
    let devices = structured(call(&client, "list_devices", json!({})).await.unwrap());
    assert_eq!(devices["devices"][0]["reservation_writes_enabled"], true);
    assert!(mock.paths().is_empty());
}

#[tokio::test]
async fn cancels_the_selected_reservation_once_and_confirms_it() {
    let mock = Mock::serve(vec![
        snapshot(true),
        soap("X_DeleteRecordSchedule", ""),
        snapshot(false),
        snapshot(false),
    ])
    .await;
    let api = device_api(&mock, true).await;
    let client = writer(&api.origin).await;
    let result = structured(call(&client, "cancel_reservation", cancel()).await.unwrap());
    assert_eq!(
        result,
        json!({"device_id": "synthetic", "reservation_id": ID})
    );
    // Repeating the call reads the device again and sends no second delete.
    let error = tool_error(call(&client, "cancel_reservation", cancel()).await.unwrap());
    assert!(error.contains("(not_found); no change was made"), "{error}");
    let deletes: Vec<_> = mock
        .payloads()
        .into_iter()
        .filter(|body| body.contains("<u:X_DeleteRecordSchedule "))
        .collect();
    assert_eq!(deletes.len(), 1);
    assert!(deletes[0].contains(&format!("<RecordScheduleID>{ID}</RecordScheduleID>")));
}

#[tokio::test]
async fn cancels_a_weekly_series_only_when_stated() {
    let (status, body) = snapshot(true);
    let weekly = String::from_utf8(body)
        .unwrap()
        .replace(
            "&gt;1&lt;/scheduledConditionID",
            "&gt;w5&lt;/scheduledConditionID",
        )
        .replace("0x65,0x123", "0x65,0x10000")
        .into_bytes();
    let mock = Mock::serve(vec![
        (status, weekly.clone()),
        (status, weekly),
        soap("X_DeleteRecordSchedule", ""),
        snapshot(false),
    ])
    .await;
    let api = device_api(&mock, true).await;
    let client = writer(&api.origin).await;
    let error = tool_error(call(&client, "cancel_reservation", cancel()).await.unwrap());
    assert!(error.contains("stated recurrence"), "{error}");
    assert_eq!(mock.paths().len(), 1);

    let mut series = cancel();
    series["recurrence"] = json!("weekly");
    series["event_id"] = json!(65536);
    let result = structured(call(&client, "cancel_reservation", series).await.unwrap());
    assert_eq!(result["reservation_id"], ID);
    assert_eq!(mock.paths().len(), 4);

    let mut daily = cancel();
    daily["recurrence"] = json!("daily");
    match call(&client, "cancel_reservation", daily).await {
        Ok(result) => assert_eq!(result.is_error, Some(true)),
        Err(error) => assert!(error.to_string().contains("daily"), "{error}"),
    }
    assert_eq!(mock.paths().len(), 4);
}

#[tokio::test]
async fn rejects_changed_past_or_invalid_selections_without_a_write() {
    let mock = Mock::serve(vec![snapshot(true)]).await;
    let api = device_api(&mock, true).await;
    let client = writer(&api.origin).await;
    let mut changed = cancel();
    changed["duration_seconds"] = json!(1801);
    let mut past = create();
    past["start_time"] = json!("2020-01-01T09:00:00+09:00");
    let mut local_time = create();
    local_time["start_time"] = json!("2100-01-01T09:00:00");
    let mut wide = create();
    wide["event_id"] = json!(65536);
    for (tool, arguments, expected) in [
        ("cancel_reservation", changed, "(failed_precondition)"),
        ("create_reservation", past, "(failed_precondition)"),
        ("create_reservation", local_time, "must be RFC 3339"),
        ("create_reservation", wide, "(invalid_argument)"),
    ] {
        let error = tool_error(call(&client, tool, arguments).await.unwrap());
        assert!(error.contains(expected), "{error}");
    }
    assert_eq!(mock.paths().len(), 1);
}

#[tokio::test]
async fn reports_an_unconfirmed_cancellation_as_unknown() {
    // The delete is accepted, but the entry is still listed afterwards.
    let mock = Mock::serve(vec![
        snapshot(true),
        soap("X_DeleteRecordSchedule", ""),
        snapshot(true),
    ])
    .await;
    let api = device_api(&mock, true).await;
    let client = writer(&api.origin).await;
    let error = tool_error(call(&client, "cancel_reservation", cancel()).await.unwrap());
    assert!(error.contains("outcome is unknown"), "{error}");
    assert!(error.contains("list_reservations"), "{error}");
    assert_eq!(mock.paths().len(), 3);
}

#[tokio::test]
async fn the_api_enforces_the_write_credential() {
    let mock = Mock::start(vec![]).await;
    let api = device_api(&mock, false).await;
    let client = writer(&api.origin).await;
    let error = tool_error(call(&client, "create_reservation", create()).await.unwrap());
    assert!(error.contains("(unauthenticated)"), "{error}");
    assert!(!error.contains(WRITE));
    // Reads keep using the read credential.
    structured(call(&client, "list_devices", json!({})).await.unwrap());
    assert!(mock.paths().is_empty());
}

/// Records creations; the first succeeds and later ones lose their outcome.
/// Like an API without recurrence support, it never confirms a weekly rule.
#[derive(Default)]
struct Recorder(Mutex<Vec<(CreateReservationRequest, String)>>);

#[allow(refining_impl_trait)]
impl ReservationService for Recorder {
    async fn create_reservation(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, CreateReservationRequest>,
    ) -> ServiceResult<CreateReservationResponse> {
        let token = ctx.headers()["authorization"].to_str().unwrap().to_owned();
        let mut requests = self.0.lock().unwrap();
        requests.push((request.to_owned_message(), token));
        if requests.len() > 1 {
            return Err(ConnectError::aborted("private-synthetic-detail"));
        }
        Response::ok(CreateReservationResponse {
            reservation_id: ID.into(),
            ..Default::default()
        })
    }

    async fn cancel_reservation(
        &self,
        _ctx: RequestContext,
        _request: ServiceRequest<'_, CancelReservationRequest>,
    ) -> ServiceResult<CancelReservationResponse> {
        Err(ConnectError::unimplemented("unused"))
    }
}

#[tokio::test]
async fn sends_the_selected_program_once_per_call_with_a_fresh_operation_id() {
    let recorder = Arc::new(Recorder::default());
    let service = ConnectRpcService::new(
        Router::new().add_service::<_, ReservationServiceRegisterMarker>(recorder.clone()),
    );
    let server = Server::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", server.local_addr().unwrap());
    let task = tokio::spawn(server.serve_with_service(service));

    let client = writer(&origin).await;
    let result = structured(call(&client, "create_reservation", create()).await.unwrap());
    assert_eq!(
        result,
        json!({"device_id": "synthetic", "reservation_id": ID})
    );
    let error = tool_error(call(&client, "create_reservation", create()).await.unwrap());
    assert!(error.contains("outcome is unknown"), "{error}");
    assert!(!error.contains("private-synthetic-detail"));

    let requests = std::mem::take(&mut *recorder.0.lock().unwrap());
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].0.recurrence, ReservationRecurrence::Once);
    let (first, token) = &requests[0];
    assert_eq!(token, &format!("Bearer {WRITE}"));
    assert_eq!(first.device_id, "synthetic");
    assert_eq!(first.broadcasting_type, 2);
    assert_eq!(first.network_id, Some(102));
    assert_eq!(first.transport_stream_id, Some(12));
    assert_eq!(first.service_id, Some(101));
    assert_eq!(first.event_id, Some(291));
    assert_eq!(first.start_time, Some(4_102_444_800));
    assert_eq!(first.duration_seconds, Some(1800));
    assert_eq!(first.operation_id.len(), 36);
    assert_ne!(first.operation_id, requests[1].0.operation_id);

    // A search result carries every field that a reservation needs.
    let mock = Mock::serve(guide_replies()).await;
    let api = device_api(&mock, false).await;
    let reader = connect(&api.origin, TOKEN).await;
    let search = json!({"query": "guide", "broadcasting_types": [2], "page_size": 1});
    let found = structured(call(&reader, "search_programs", search).await.unwrap());
    let mut selected = create();
    for (field, value) in selected.as_object_mut().unwrap() {
        if field != "device_id" {
            *value = found["programs"][0][field].clone();
        }
    }
    let _ = call(&client, "create_reservation", selected).await.unwrap();
    let (request, _) = recorder.0.lock().unwrap().remove(0);
    assert_eq!(request.broadcasting_type, 2);
    assert_eq!(request.network_id, Some(102));
    assert_eq!(request.transport_stream_id, Some(12));
    assert_eq!(request.service_id, Some(101));
    assert!(request.event_id.is_some());
    assert_eq!(request.start_time, Some(1_797_519_600));
    assert_eq!(request.duration_seconds, Some(3600));

    let mut weekly = create();
    weekly["recurrence"] = json!("weekly");
    let error = tool_error(call(&client, "create_reservation", weekly).await.unwrap());
    assert!(error.contains("did not confirm it as weekly"), "{error}");
    assert_eq!(
        recorder.0.lock().unwrap()[0].0.recurrence,
        ReservationRecurrence::Weekly
    );
    task.abort();
}
