use connectrpc::Server;
use nasne_api::{Config, service};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    task::JoinHandle,
};
const READ: &str = "synthetic-read-token-0000000000000000";
const WRITE: &str = "synthetic-write-token-0000000000000000";
const ID: &str = "18446744073709551615";
const KEY: &str = "synthetic-operation-0000000000000001";
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn envelope(action: &str, inner: &str) -> String {
    format!(
        "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body><u:{action}Response xmlns:u=\"urn:schemas-xsrs-org:service:X_ScheduledRecording:2\">{inner}</u:{action}Response></s:Body></s:Envelope>"
    )
}
fn snapshot(has_item: bool) -> String {
    let item = if has_item {
        format!(
            "<item id=\"{ID}\"><scheduledStartDateTime>2100-01-01T09:00:00+09:00</scheduledStartDateTime><scheduledDuration>1800</scheduledDuration><scheduledConditionID>1</scheduledConditionID><scheduledChannelID broadcastingType=\"2\" channelType=\"2\">0x65</scheduledChannelID><desiredMatchingID type=\"SI_PROGRAMID\">0x66,0xc,0x65,0x123</desiredMatchingID><recordingFlag>0</recordingFlag><desiredQualityMode>100</desiredQualityMode><recordDestinationID>HDD</recordDestinationID></item>"
        )
    } else {
        String::new()
    };
    envelope(
        "X_GetRecordScheduleList",
        &format!(
            "<Result>{}</Result><NumberReturned>{}</NumberReturned><TotalMatches>{}</TotalMatches><UpdateID>0</UpdateID>",
            xml_escape(&format!(
                "<xsrs xmlns=\"urn:schemas-xsrs-org:metadata-1-0/x_srs/\">{item}</xsrs>"
            )),
            u8::from(has_item),
            u8::from(has_item)
        ),
    )
}
struct Fixture {
    origin: String,
    requests: Arc<Mutex<Vec<String>>>,
    task: JoinHandle<()>,
    api: JoinHandle<Result<(), Box<dyn std::error::Error + Send + Sync>>>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
        self.api.abort();
    }
}
impl Fixture {
    async fn start(replies: Vec<(u16, String, Duration)>, enabled: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let device = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let capture = requests.clone();
        let task = tokio::spawn(async move {
            for (status, body, delay) in replies {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut raw = Vec::new();
                while !raw.ends_with(b"\r\n\r\n") {
                    raw.push(stream.read_u8().await.unwrap());
                    assert!(raw.len() < 8192);
                }
                let headers = String::from_utf8(raw).unwrap();
                let length = headers
                    .lines()
                    .find_map(|s| {
                        s.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|s| s.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                let mut payload = vec![0; length];
                stream.read_exact(&mut payload).await.unwrap();
                capture
                    .lock()
                    .unwrap()
                    .push(format!("{headers}{}", String::from_utf8(payload).unwrap()));
                tokio::time::sleep(delay).await;
                if status != 0 {
                    let _ = stream.write_all(format!("HTTP/1.1 {status} Mock\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
                }
            }
        });
        let server = Server::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", server.local_addr().unwrap());
        let mut config = Config::new("synthetic", &device, READ)
            .unwrap()
            .with_schedule_origin(&device)
            .unwrap();
        if enabled {
            config = config.with_write_token(WRITE).unwrap();
        }
        let api = tokio::spawn(server.serve_with_service(service(config)));
        Self {
            origin,
            requests,
            task,
            api,
        }
    }
    async fn call(&self, method: &str, data: Value, token: &str) -> (u16, Value) {
        let response = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .post(format!(
                "{}/nasne.v1.ReservationService/{method}",
                self.origin
            ))
            .bearer_auth(token)
            .header("connect-protocol-version", "1")
            .json(&data)
            .send()
            .await
            .unwrap();
        (response.status().as_u16(), response.json().await.unwrap())
    }
}
fn cancel() -> Value {
    json!({"deviceId":"synthetic","operationId":KEY,"reservationId":ID,"expectedStartTime":"4102444800","expectedDurationSeconds":1800,"expectedBroadcastingType":2,"expectedServiceId":101,"expectedEventId":291})
}
fn ok(body: String) -> (u16, String, Duration) {
    (200, body, Duration::ZERO)
}

#[tokio::test]
async fn confirms_cancel_once_and_replays_the_result_without_another_write() {
    let f = Fixture::start(
        vec![
            ok(snapshot(true)),
            ok(envelope("X_DeleteRecordSchedule", "")),
            ok(snapshot(false)),
        ],
        true,
    )
    .await;
    assert_eq!(
        f.call("CancelReservation", cancel(), READ).await.1["code"],
        "permission_denied"
    );
    assert_eq!(
        f.call("CancelReservation", cancel(), "wrong").await.1["code"],
        "unauthenticated"
    );
    let (status, result) = f.call("CancelReservation", cancel(), WRITE).await;
    assert_eq!(status, 200);
    assert_eq!(result["reservationId"], ID);
    assert_eq!(f.call("CancelReservation", cancel(), WRITE).await.1, result);
    let mut changed = cancel();
    changed["expectedDurationSeconds"] = json!(60);
    assert_eq!(
        f.call("CancelReservation", changed, WRITE).await.1["code"],
        "already_exists"
    );
    let requests = f.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[1].contains("#X_DeleteRecordSchedule"));
    assert!(requests[1].contains(&format!("<RecordScheduleID>{ID}</RecordScheduleID>")));
}

#[tokio::test]
async fn unknown_delete_outcome_is_sticky_and_is_never_resent() {
    let f = Fixture::start(
        vec![
            ok(snapshot(true)),
            (0, String::new(), Duration::ZERO),
            ok(snapshot(true)),
        ],
        true,
    )
    .await;
    for _ in 0..2 {
        assert_eq!(
            f.call("CancelReservation", cancel(), WRITE).await.1["code"],
            "aborted"
        );
    }
    assert_eq!(f.requests.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn rejects_disabled_stale_and_recurring_reservations_before_delete() {
    let f = Fixture::start(vec![], false).await;
    assert_eq!(
        f.call("CancelReservation", cancel(), READ).await.1["code"],
        "permission_denied"
    );
    assert_eq!(f.requests.lock().unwrap().len(), 0);
    for response in [
        snapshot(true).replace(
            "&gt;1&lt;/scheduledConditionID",
            "&gt;w1&lt;/scheduledConditionID",
        ),
        snapshot(true).replace("&gt;0&lt;/recordingFlag", "&gt;1&lt;/recordingFlag"),
        snapshot(true).replace(
            "&gt;1800&lt;/scheduledDuration",
            "&gt;1801&lt;/scheduledDuration",
        ),
    ] {
        let f = Fixture::start(vec![ok(response)], true).await;
        assert_eq!(
            f.call("CancelReservation", cancel(), WRITE).await.1["code"],
            "failed_precondition"
        );
        assert_eq!(f.requests.lock().unwrap().len(), 1);
    }
}

#[test]
fn writer_configuration_requires_a_separate_valid_secret() {
    for write in [READ, "short", "private\ninvalid-token-0000000000000000000"] {
        assert!(
            Config::new("synthetic", "http://127.0.0.1:9", READ)
                .unwrap()
                .with_write_token(write)
                .is_err()
        );
    }
}

#[tokio::test]
async fn finishes_read_back_after_the_callers_deadline_and_replays_the_receipt() {
    let f = Fixture::start(
        vec![
            (200, snapshot(true), Duration::from_millis(250)),
            ok(envelope("X_DeleteRecordSchedule", "")),
            ok(snapshot(false)),
        ],
        true,
    )
    .await;
    let response = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!(
            "{}/nasne.v1.ReservationService/CancelReservation",
            f.origin
        ))
        .bearer_auth(WRITE)
        .header("connect-protocol-version", "1")
        .header("connect-timeout-ms", "100")
        .json(&cancel())
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.json::<Value>().await.unwrap()["code"],
        "deadline_exceeded"
    );
    let result = f.call("CancelReservation", cancel(), WRITE).await;
    assert_eq!(result.0, 200);
    assert_eq!(result.1["reservationId"], ID);
    assert_eq!(f.requests.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn malformed_and_cross_device_requests_do_not_contact_the_device() {
    let f = Fixture::start(vec![], true).await;
    for (field, value, code) in [
        ("operationId", json!("short"), "invalid_argument"),
        ("reservationId", json!("<injected>"), "invalid_argument"),
        ("deviceId", json!("other"), "not_found"),
        ("expectedEventId", json!(65536), "invalid_argument"),
        ("expectedStartTime", json!("-1"), "invalid_argument"),
    ] {
        let mut request = cancel();
        request[field] = value;
        assert_eq!(
            f.call("CancelReservation", request, WRITE).await.1["code"],
            code
        );
    }
    assert_eq!(f.call("CreateReservation", json!({"deviceId":"synthetic","operationId":KEY,"broadcastingType":2,"networkId":1,"transportStreamId":2,"serviceId":3,"eventId":65536,"startTime":"4102444800","durationSeconds":1800}), WRITE).await.1["code"], "invalid_argument");
    assert_eq!(f.requests.lock().unwrap().len(), 0);
}

#[tokio::test]
async fn rejects_inconsistent_snapshot_counts_and_soap_faults_without_retrying() {
    for body in [
        snapshot(true).replace("<NumberReturned>1", "<NumberReturned>2"),
        snapshot(true).replace("<TotalMatches>1", "<TotalMatches>257"),
    ] {
        let f = Fixture::start(vec![ok(body)], true).await;
        assert_eq!(
            f.call("CancelReservation", cancel(), WRITE).await.1["code"],
            "data_loss"
        );
        assert_eq!(f.requests.lock().unwrap().len(), 1);
    }
    let fault = "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body><s:Fault><detail><UPnPError xmlns=\"urn:schemas-upnp-org:control-1-0\"><errorCode>830</errorCode><errorDescription>private-synthetic-detail</errorDescription></UPnPError></detail></s:Fault></s:Body></s:Envelope>";
    let f = Fixture::start(
        vec![ok(snapshot(true)), (500, fault.into(), Duration::ZERO)],
        true,
    )
    .await;
    let (_, result) = f.call("CancelReservation", cancel(), WRITE).await;
    assert_eq!(result["code"], "failed_precondition");
    assert!(!result.to_string().contains("private-synthetic-detail"));
    assert_eq!(f.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn never_cancels_a_reservation_without_a_program_matching_identity() {
    let response = snapshot(true).replace("&lt;desiredMatchingID type=&quot;SI_PROGRAMID&quot;&gt;0x66,0xc,0x65,0x123&lt;/desiredMatchingID&gt;", "");
    let f = Fixture::start(vec![ok(response)], true).await;
    assert_eq!(
        f.call("CancelReservation", cancel(), WRITE).await.1["code"],
        "failed_precondition"
    );
    assert_eq!(f.requests.lock().unwrap().len(), 1);
}

const MATCHING: &str = "&lt;desiredMatchingID type=&quot;SI_PROGRAMID&quot;&gt;0x66,0xc,0x65,0x123&lt;/desiredMatchingID&gt;";

fn with_rule(rule: &str) -> String {
    snapshot(true).replace(
        "&gt;1&lt;/scheduledConditionID",
        &format!("&gt;{rule}&lt;/scheduledConditionID"),
    )
}

fn cancel_weekly() -> Value {
    let mut request = cancel();
    request["expectedRecurrence"] = json!("RESERVATION_RECURRENCE_WEEKLY");
    request
}

#[tokio::test]
async fn cancels_a_weekly_series_with_or_without_a_current_target() {
    let mut no_event = cancel_weekly();
    no_event.as_object_mut().unwrap().remove("expectedEventId");
    let mut no_target = cancel_weekly();
    no_target["expectedEventId"] = json!(65536);
    let mut ended = no_target.clone();
    ended["expectedStartTime"] = json!("1577836800");
    let without_target = with_rule("w5").replace("0x65,0x123", "0x65,0x10000");
    for (listed, request) in [
        (with_rule("w5"), cancel_weekly()),
        (with_rule("w5").replace(MATCHING, ""), no_event),
        (with_rule("w5").replace(MATCHING, ""), no_target.clone()),
        (without_target.clone(), no_target),
        (
            without_target.replace("2100-01-01T09", "2020-01-01T09"),
            ended,
        ),
    ] {
        let f = Fixture::start(
            vec![
                ok(listed),
                ok(envelope("X_DeleteRecordSchedule", "")),
                ok(snapshot(false)),
            ],
            true,
        )
        .await;
        let (status, result) = f.call("CancelReservation", request, WRITE).await;
        assert_eq!((status, &result["reservationId"]), (200, &json!(ID)));
        let requests = f.requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests[1].contains(&format!("<RecordScheduleID>{ID}</RecordScheduleID>")));
    }
}

#[tokio::test]
async fn never_cancels_a_series_that_differs_from_the_request() {
    let mut no_event = cancel_weekly();
    no_event.as_object_mut().unwrap().remove("expectedEventId");
    let mut other_event = cancel_weekly();
    other_event["expectedEventId"] = json!(292);
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
        - 60;
    let mut active = cancel_weekly();
    active["expectedStartTime"] = json!(started.to_string());
    let active_start = chrono::DateTime::from_timestamp(started, 0)
        .unwrap()
        .to_rfc3339();
    for (listed, request) in [
        // One-off requests never match a series, and the reverse.
        (with_rule("w5"), cancel()),
        (with_rule("1"), cancel_weekly()),
        // Other and unrecognized rules are not weekly.
        (with_rule("d"), cancel_weekly()),
        (with_rule("w15"), cancel_weekly()),
        (with_rule("w8"), cancel_weekly()),
        // A listed target must be stated and match.
        (with_rule("w5"), no_event),
        (with_rule("w5"), other_event),
        (
            with_rule("w5").replace("&gt;1800&lt;", "&gt;1801&lt;"),
            cancel_weekly(),
        ),
        (
            with_rule("w5").replace("&gt;0&lt;/recordingFlag", "&gt;1&lt;/recordingFlag"),
            cancel_weekly(),
        ),
        // On air, even if the device does not report a recording.
        (
            with_rule("w5").replace("2100-01-01T09:00:00+09:00", &active_start),
            active,
        ),
    ] {
        let f = Fixture::start(vec![ok(listed)], true).await;
        assert_eq!(
            f.call("CancelReservation", request, WRITE).await.1["code"],
            "failed_precondition"
        );
        assert_eq!(f.requests.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn rejects_unsupported_recurrence_changes_without_device_access() {
    let f = Fixture::start(vec![], true).await;
    let mut one_off = cancel();
    one_off.as_object_mut().unwrap().remove("expectedEventId");
    assert_eq!(
        f.call("CancelReservation", one_off, WRITE).await.1["code"],
        "invalid_argument"
    );
    for rule in [json!("RESERVATION_RECURRENCE_DAILY"), json!(6), json!(99)] {
        let mut request = cancel();
        request["expectedRecurrence"] = rule.clone();
        assert_eq!(
            f.call("CancelReservation", request, WRITE).await.1["code"],
            "invalid_argument"
        );
        let create = json!({"deviceId":"synthetic","operationId":KEY,"broadcastingType":2,"networkId":1,"transportStreamId":2,"serviceId":3,"eventId":4,"startTime":"4102444800","durationSeconds":1800,"recurrence":rule});
        assert_eq!(
            f.call("CreateReservation", create, WRITE).await.1["code"],
            "invalid_argument"
        );
    }
    assert_eq!(f.requests.lock().unwrap().len(), 0);
}
