//! Channel, recording, reservation-list, and guide tools through the real API.

mod common;

use common::*;
use serde_json::{Value, json};

const RECORDINGS: &str = include_str!("../../../tests/fixtures/programs/recordings.json");
const RESERVATIONS: &str = include_str!("../../../tests/fixtures/programs/reservations.json");
const CHANNELS: &str = r#"{"errorcode":0,"channel":[
    {"networkId":102,"transportStreamId":12,"serviceId":101,"serviceType":1,"channelNumber":11,"serviceName":"Synthetic One"},
    {"networkId":102,"transportStreamId":12,"serviceId":102,"serviceType":1}
]}"#;

async fn api(mock: &Mock) -> Api {
    let config = nasne_api::Config::new("synthetic", &mock.origin, TOKEN)
        .unwrap()
        .with_schedule_origin(&mock.origin)
        .unwrap()
        .with_media_origin(&mock.origin)
        .unwrap();
    Api::serve(config).await
}

#[tokio::test]
async fn lists_channels_with_unknown_values_as_null() {
    let mock = Mock::start(vec![(200, CHANNELS)]).await;
    let api = api(&mock).await;
    let client = connect(&api.origin, TOKEN).await;
    let result = structured(
        call(&client, "list_channels", json!({"broadcasting_type": 2}))
            .await
            .unwrap(),
    );
    assert_eq!(
        result,
        json!({"device_id": "synthetic", "channels": [
            {"broadcasting_type": 2, "network_id": 102, "transport_stream_id": 12,
             "service_id": 101, "name": "Synthetic One", "channel_number": 11},
            {"broadcasting_type": 2, "network_id": 102, "transport_stream_id": 12,
             "service_id": 102, "name": null, "channel_number": null}
        ]})
    );
    // The API rejects an unknown band before contacting the device.
    let error = tool_error(
        call(&client, "list_channels", json!({"broadcasting_type": 9}))
            .await
            .unwrap(),
    );
    assert!(error.contains("(invalid_argument)"), "{error}");
    assert_eq!(mock.paths(), ["/status/channelListGet?broadcastingType=2"]);
}

#[tokio::test]
async fn pages_recordings_and_preserves_ids_and_times() {
    let mut page: Value = serde_json::from_str(RECORDINGS).unwrap();
    let total = page["item"].as_array().unwrap().len();
    page["item"].as_array_mut().unwrap().truncate(2);
    page["numberReturned"] = json!(2);
    page["totalMatches"] = json!(total);
    let mock = Mock::serve(vec![(200, page.to_string().into_bytes())]).await;
    let api = api(&mock).await;
    let client = connect(&api.origin, TOKEN).await;
    let result = structured(
        call(&client, "list_recordings", json!({"page_size": 2}))
            .await
            .unwrap(),
    );
    assert_eq!(result["total_count"], json!(total));
    assert_eq!(result["next_offset"], 2);
    let first = &result["recordings"][0];
    assert_eq!(first["id"], "18446744073709551615");
    assert_eq!(first["start_time"], "2026-12-18T18:00:00+09:00");
    assert_eq!(first["duration_seconds"], 3600);
    assert_eq!(first["storage_id"], 0);
    assert_eq!(first["network_id"], Value::Null);
    let paths = mock.paths();
    assert!(paths[0].starts_with("/recorded/titleListGet?"), "{paths:?}");
    assert!(paths[0].contains("requestedCount=2"), "{paths:?}");

    let error = tool_error(
        call(&client, "list_recordings", json!({"page_size": 65}))
            .await
            .unwrap(),
    );
    assert!(error.contains("(invalid_argument)"), "{error}");
}

#[tokio::test]
async fn lists_reservations_with_the_fields_a_cancellation_needs() {
    // The recurrence read fails, so the list succeeds without rules.
    let mock = Mock::start(vec![(200, RESERVATIONS), (500, "{}"), (500, "{}")]).await;
    let api = api(&mock).await;
    let client = connect(&api.origin, TOKEN).await;
    let result = structured(call(&client, "list_reservations", json!({})).await.unwrap());
    assert_eq!(result["total_count"], 5);
    assert_eq!(result["next_offset"], Value::Null);
    let second = &result["reservations"][1];
    for (field, value) in [
        ("id", json!("9007199254740994")),
        ("start_time", json!("2026-12-20T20:00:00+09:00")),
        ("duration_seconds", json!(3600)),
        ("broadcasting_type", json!(2)),
        ("service_id", json!(101)),
        ("event_id", json!(301)),
        ("conflict_id", json!("987")),
        ("recurrence", Value::Null),
    ] {
        assert_eq!(second[field], value, "{field}");
    }
    let error = tool_error(call(&client, "list_reservations", json!({})).await.unwrap());
    assert!(error.contains("(unavailable)"), "{error}");
}

#[tokio::test]
async fn labels_reservation_recurrence_by_id() {
    let rules = [
        ("9007199254740997", "zz"),
        ("9007199254740993", "w6"),
        ("9007199254740994", "1"),
        ("9007199254740995", "w15"),
    ];
    let items: String = rules
        .iter()
        .map(|(id, rule)| format!("<item id=\"{id}\"><scheduledStartDateTime>2100-01-01T09:00:00+09:00</scheduledStartDateTime><scheduledDuration>1800</scheduledDuration><scheduledConditionID>{rule}</scheduledConditionID><scheduledChannelID broadcastingType=\"2\" channelType=\"2\">0x65</scheduledChannelID><recordingFlag>0</recordingFlag><desiredQualityMode>100</desiredQualityMode><recordDestinationID>HDD</recordDestinationID></item>"))
        .collect();
    let list = format!("<xsrs xmlns=\"urn:schemas-xsrs-org:metadata-1-0/x_srs/\">{items}</xsrs>")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let count = rules.len();
    let snapshot = format!(
        "<s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body><u:X_GetRecordScheduleListResponse xmlns:u=\"urn:schemas-xsrs-org:service:X_ScheduledRecording:2\"><Result>{list}</Result><NumberReturned>{count}</NumberReturned><TotalMatches>{count}</TotalMatches><UpdateID>0</UpdateID></u:X_GetRecordScheduleListResponse></s:Body></s:Envelope>"
    );
    let mock = Mock::serve(vec![(200, RESERVATIONS.into()), (200, snapshot.into())]).await;
    let api = api(&mock).await;
    let client = connect(&api.origin, TOKEN).await;
    let result = structured(call(&client, "list_reservations", json!({})).await.unwrap());
    let found: Vec<_> = result["reservations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["recurrence"].clone())
        .collect();
    assert_eq!(
        json!(found),
        json!(["weekly", "once", "monday_to_friday", null, "other"])
    );
    assert_eq!(mock.paths()[1], "/XSRS");
}

#[tokio::test]
async fn reads_a_guide_window_and_filters_one_channel() {
    let mock = Mock::serve(guide_replies()).await;
    let api = api(&mock).await;
    let client = connect(&api.origin, TOKEN).await;
    let mut arguments = json!({
        "broadcasting_type": 2,
        "start_time": "2026-12-18T00:00:00+09:00",
        "end_time": "2026-12-17T17:00:00Z"
    });
    let all = structured(
        call(&client, "get_program_guide", arguments.clone())
            .await
            .unwrap(),
    );
    assert_eq!(all["truncated"], false);
    assert_eq!(all["channels"].as_array().unwrap().len(), 2);
    let programs = all["programs"].as_array().unwrap();
    assert!(!programs.is_empty());
    assert!(programs.iter().any(|p| p["service_id"] == 102));
    assert!(
        programs
            .iter()
            .any(|p| p["start_time"] == "2026-12-18T00:00:00+09:00")
    );

    arguments["service_id"] = json!(101);
    let one = structured(call(&client, "get_program_guide", arguments).await.unwrap());
    assert_eq!(one["channels"].as_array().unwrap().len(), 1);
    let filtered = one["programs"].as_array().unwrap();
    assert!(!filtered.is_empty() && filtered.len() < programs.len());
    assert!(filtered.iter().all(|p| p["service_id"] == 101));
}

#[tokio::test]
async fn rejects_invalid_guide_windows_before_device_access() {
    let mock = Mock::start(vec![]).await;
    let api = api(&mock).await;
    let client = connect(&api.origin, TOKEN).await;
    for (start, end, expected) in [
        (
            "2026-12-18T00:00:00",
            "2026-12-18T02:00:00+09:00",
            "start_time must be RFC 3339",
        ),
        (
            "2026-12-18T00:00:00+09:00",
            "tomorrow",
            "end_time must be RFC 3339",
        ),
        (
            "2026-12-18T00:00:00+09:00",
            "2026-12-19T00:00:01+09:00",
            "(invalid_argument)",
        ),
    ] {
        let arguments = json!({"broadcasting_type": 2, "start_time": start, "end_time": end});
        let error = tool_error(call(&client, "get_program_guide", arguments).await.unwrap());
        assert!(error.contains(expected), "{error}");
    }
    assert!(mock.paths().is_empty());
}

#[tokio::test]
async fn searches_the_guide_and_marks_unread_bands() {
    // Only the terrestrial guide can be read.
    let mut replies = guide_replies();
    replies.extend([(503, b"private".to_vec()), (503, b"private".to_vec())]);
    let mock = Mock::serve(replies).await;
    let api = api(&mock).await;
    let client = connect(&api.origin, TOKEN).await;
    let result = structured(
        call(
            &client,
            "search_programs",
            json!({"query": "ＧＵＩＤＥ 00", "page_size": 3}),
        )
        .await
        .unwrap(),
    );
    assert_eq!(result["device_id"], "synthetic");
    assert_eq!(result["total_count"], 16);
    assert_eq!(result["next_offset"], 3);
    assert_eq!(result["complete"], false);
    assert_eq!(result["unavailable_broadcasting_types"], json!([3, 4]));
    assert_eq!(result["programs"].as_array().unwrap().len(), 3);

    let result = structured(
        call(
            &client,
            "search_programs",
            json!({
                "query": "guide", "broadcasting_types": [2], "service_id": 102,
                "start_time": "2026-12-19T01:00:00+09:00", "end_time": "2026-12-18T17:00:00Z"
            }),
        )
        .await
        .unwrap(),
    );
    assert_eq!(result["total_count"], 1);
    assert_eq!(result["next_offset"], Value::Null);
    assert_eq!(result["complete"], true);
    assert_eq!(result["unavailable_broadcasting_types"], json!([]));
    let program = &result["programs"][0];
    assert_eq!(program["title"], "Guide program 01 2");
    assert_eq!(program["start_time"], "2026-12-19T01:00:00+09:00");
    assert_eq!(program["channel_name"], Value::Null);
    assert_eq!(mock.paths().len(), 6);
}

#[tokio::test]
async fn reports_failed_and_invalid_searches_without_results() {
    let mock = Mock::start(vec![(503, "private"), (503, "private"), (503, "private")]).await;
    let api = api(&mock).await;
    let client = connect(&api.origin, TOKEN).await;
    let error = tool_error(
        call(&client, "search_programs", json!({"query": "guide"}))
            .await
            .unwrap(),
    );
    assert!(error.contains("(unavailable)"), "{error}");
    assert!(!error.contains("private"), "{error}");
    for (arguments, expected) in [
        (json!({"query": " "}), "(invalid_argument)"),
        (
            json!({"query": "a", "broadcasting_types": [1]}),
            "(invalid_argument)",
        ),
        (json!({"query": "a", "page_size": 65}), "(invalid_argument)"),
        (
            json!({"query": "a", "start_time": "2026-12-18T00:00:00"}),
            "start_time must be RFC 3339",
        ),
        (
            json!({"query": "a", "end_time": "next week"}),
            "end_time must be RFC 3339",
        ),
    ] {
        let error = tool_error(call(&client, "search_programs", arguments).await.unwrap());
        assert!(error.contains(expected), "{error}");
    }
    assert_eq!(mock.paths().len(), 3);
}
