use std::time::Duration;

use nasne_sdk::{Error, MAX_RESPONSE_BYTES, NasneClient};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    task::JoinHandle,
};

const NAME: &str = include_str!("../../../tests/fixtures/status/box-name.json");
const STATUS: &str = include_str!("../../../tests/fixtures/status/box-status.json");
const HDDS: &str = include_str!("../../../tests/fixtures/status/hdd-list.json");
const INFO: &str = include_str!("../../../tests/fixtures/status/hdd-info.json");

struct Mock {
    origin: String,
    task: JoinHandle<()>,
}

impl Mock {
    async fn start(replies: Vec<(&str, String, Duration)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let replies: Vec<_> = replies
            .into_iter()
            .map(|(p, r, d)| (p.to_owned(), r, d))
            .collect();
        let task = tokio::spawn(async move {
            for (path, reply, delay) in replies {
                let (mut stream, _) = listener.accept().await.unwrap();
                let request = read_request(&mut stream).await;
                assert_eq!(
                    request.lines().next().unwrap(),
                    format!("GET {path} HTTP/1.1")
                );
                tokio::time::sleep(delay).await;
                // Timeout/size-limit tests deliberately close the connection early.
                let _ = stream.write_all(reply.as_bytes()).await;
            }
        });
        Self { origin, task }
    }

    async fn json(path: &str, body: &str) -> Self {
        Self::start(vec![(path, http(200, body), Duration::ZERO)]).await
    }

    async fn finish(&mut self) {
        tokio::time::timeout(Duration::from_secs(3), &mut self.task)
            .await
            .unwrap()
            .unwrap();
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn http(status: u16, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} Mock\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

async fn read_request(stream: &mut tokio::net::TcpStream) -> String {
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        request.push(stream.read_u8().await.unwrap());
        assert!(request.len() < 8192);
    }
    String::from_utf8(request).unwrap()
}

#[tokio::test]
async fn reads_all_four_endpoints_and_preserves_unknown_states() {
    let mut mock = Mock::start(vec![
        ("/status/boxNameGet", http(200, NAME), Duration::ZERO),
        (
            "/status/boxStatusListGet",
            http(200, STATUS),
            Duration::ZERO,
        ),
        ("/status/HDDListGet", http(200, HDDS), Duration::ZERO),
        ("/status/HDDInfoGet?id=7", http(200, INFO), Duration::ZERO),
    ])
    .await;
    let client = NasneClient::new(&mock.origin).unwrap();
    assert_eq!(client.get_device_name().await.unwrap(), "Synthetic nasne");
    let tuning = client
        .get_device_status()
        .await
        .unwrap()
        .tuning_status
        .unwrap();
    assert_eq!(tuning.status, 987);
    assert_eq!(tuning.network_id, Some(1));
    assert_eq!(tuning.transport_stream_id, Some(2));
    assert_eq!(tuning.service_id, Some(3));
    let hdds = client.list_hdds().await.unwrap();
    assert_eq!(hdds.iter().map(|h| h.id).collect::<Vec<_>>(), [0, 7]);
    assert_eq!(hdds[1].mount_status, Some(987));
    let storage = client.get_storage_info(7).await.unwrap();
    assert_eq!(storage.name.as_deref(), Some("Synthetic HDD"));
    assert_eq!(storage.total_bytes, Some(1_000_000_000_000));
    assert_eq!(storage.used_bytes, Some(400_000_000_000));
    assert_eq!(storage.free_bytes, Some(600_000_000_000));
    mock.finish().await;
}

#[tokio::test]
async fn missing_optional_values_stay_unknown_and_empty_lists_are_valid() {
    let mut mock = Mock::start(vec![
        (
            "/status/boxStatusListGet",
            http(200, r#"{"errorcode":0}"#),
            Duration::ZERO,
        ),
        (
            "/status/HDDInfoGet?id=0",
            http(
                200,
                r#"{"errorcode":0,"HDD":{"id":0,"totalVolumeSize":null,"usedVolumeSize":0}}"#,
            ),
            Duration::ZERO,
        ),
        (
            "/status/HDDListGet",
            http(200, r#"{"errorcode":0,"number":0,"HDD":[]}"#),
            Duration::ZERO,
        ),
    ])
    .await;
    let client = NasneClient::new(&mock.origin).unwrap();
    assert_eq!(
        client.get_device_status().await.unwrap().tuning_status,
        None
    );
    let storage = client.get_storage_info(0).await.unwrap();
    assert_eq!(storage.total_bytes, None);
    assert_eq!(storage.used_bytes, Some(0));
    assert_eq!(storage.free_bytes, None);
    assert!(client.list_hdds().await.unwrap().is_empty());
    mock.finish().await;
}

#[tokio::test]
async fn device_errors_take_precedence_over_missing_payloads() {
    for code in [-1, 1, 987] {
        let mut mock = Mock::json(
            "/status/HDDInfoGet?id=0",
            &format!(r#"{{"errorcode":{code}}}"#),
        )
        .await;
        let result = NasneClient::new(&mock.origin)
            .unwrap()
            .get_storage_info(0)
            .await;
        assert!(matches!(result, Err(Error::Device(c)) if c == code));
        mock.finish().await;
    }
}

#[tokio::test]
async fn rejects_invalid_json_error_codes_and_required_name() {
    for body in [
        "not JSON",
        "",
        "null",
        r#"{"name":"private"}"#,
        r#"{"errorcode":"0","name":"private"}"#,
        r#"{"errorcode":0}"#,
        r#"{"errorcode":0,"name":null}"#,
    ] {
        let mut mock = Mock::json("/status/boxNameGet", body).await;
        let result = NasneClient::new(&mock.origin)
            .unwrap()
            .get_device_name()
            .await;
        assert!(
            matches!(result, Err(Error::InvalidResponse(_))),
            "{result:?}"
        );
        mock.finish().await;
    }
}

#[tokio::test]
async fn rejects_malformed_storage_and_inconsistent_disk_lists() {
    for hdd in [
        r#"{}"#,
        r#"{"id":1}"#,
        r#"{"id":0,"totalVolumeSize":-1}"#,
        r#"{"id":0,"totalVolumeSize":1.5}"#,
        r#"{"id":0,"totalVolumeSize":"10"}"#,
        r#"{"id":0,"totalVolumeSize":18446744073709551616}"#,
        r#"{"id":0,"totalVolumeSize":10,"usedVolumeSize":11}"#,
        r#"{"id":0,"totalVolumeSize":10,"freeVolumeSize":11}"#,
    ] {
        let mut mock = Mock::json(
            "/status/HDDInfoGet?id=0",
            &format!(r#"{{"errorcode":0,"HDD":{hdd}}}"#),
        )
        .await;
        let result = NasneClient::new(&mock.origin)
            .unwrap()
            .get_storage_info(0)
            .await;
        assert!(
            matches!(result, Err(Error::InvalidResponse(_))),
            "{result:?}"
        );
        mock.finish().await;
    }
    for body in [
        r#"{"errorcode":0,"number":1,"HDD":[]}"#,
        r#"{"errorcode":0,"number":2,"HDD":[{"id":0},{"id":0}]}"#,
        r#"{"errorcode":0,"number":1,"HDD":[{}]}"#,
    ] {
        let mut mock = Mock::json("/status/HDDListGet", body).await;
        assert!(matches!(
            NasneClient::new(&mock.origin).unwrap().list_hdds().await,
            Err(Error::InvalidResponse(_))
        ));
        mock.finish().await;
    }
}

#[tokio::test]
async fn accepts_exact_integer_capacity_limits_without_rounding() {
    let mut mock = Mock::json("/status/HDDInfoGet?id=0", r#"{"errorcode":0,"HDD":{"id":0,"totalVolumeSize":18446744073709551615,"usedVolumeSize":0,"freeVolumeSize":18446744073709551615}}"#).await;
    let storage = NasneClient::new(&mock.origin)
        .unwrap()
        .get_storage_info(0)
        .await
        .unwrap();
    assert_eq!(storage.total_bytes, Some(u64::MAX));
    assert_eq!(storage.used_bytes, Some(0));
    mock.finish().await;
}

#[tokio::test]
async fn rejects_malformed_tuning_status_instead_of_reporting_idle() {
    for tuning in [
        r#"{}"#,
        r#"{"status":null}"#,
        r#"{"status":"idle"}"#,
        r#"{"status":0,"serviceId":-1}"#,
    ] {
        let mut mock = Mock::json(
            "/status/boxStatusListGet",
            &format!(r#"{{"errorcode":0,"tuningStatus":{tuning}}}"#),
        )
        .await;
        assert!(matches!(
            NasneClient::new(&mock.origin)
                .unwrap()
                .get_device_status()
                .await,
            Err(Error::InvalidResponse(_))
        ));
        mock.finish().await;
    }
}

#[tokio::test]
async fn cloned_clients_serialize_requests_until_the_body_is_complete() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = NasneClient::new(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let clone = client.clone();
    let first = tokio::spawn(async move { client.get_device_name().await });
    let (mut stream, _) = listener.accept().await.unwrap();
    assert!(
        read_request(&mut stream)
            .await
            .starts_with("GET /status/boxNameGet ")
    );
    let reply = http(200, NAME);
    let (headers, body) = reply.split_once("\r\n\r\n").unwrap();
    stream
        .write_all(format!("{headers}\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let second = tokio::spawn(async move { clone.get_device_status().await });
    assert!(
        tokio::time::timeout(Duration::from_millis(50), listener.accept())
            .await
            .is_err()
    );
    stream.write_all(body.as_bytes()).await.unwrap();
    let (mut next, _) = tokio::time::timeout(Duration::from_secs(2), listener.accept())
        .await
        .unwrap()
        .unwrap();
    assert!(
        read_request(&mut next)
            .await
            .starts_with("GET /status/boxStatusListGet ")
    );
    next.write_all(http(200, STATUS).as_bytes()).await.unwrap();
    assert_eq!(first.await.unwrap().unwrap(), "Synthetic nasne");
    assert_eq!(
        second.await.unwrap().unwrap().tuning_status.unwrap().status,
        987
    );
}

#[tokio::test]
async fn http_failures_and_redirects_are_not_followed() {
    let destination = TcpListener::bind("127.0.0.1:0").await.unwrap();
    for status in [301, 302, 307, 400, 404, 500, 503] {
        let reply = format!(
            "HTTP/1.1 {status} Mock\r\nLocation: http://{}/private\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            destination.local_addr().unwrap()
        );
        let mut mock = Mock::start(vec![("/status/boxNameGet", reply, Duration::ZERO)]).await;
        assert!(
            matches!(NasneClient::new(&mock.origin).unwrap().get_device_name().await, Err(Error::HttpStatus(s)) if s == status)
        );
        mock.finish().await;
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(50), destination.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn enforces_body_limit_with_and_without_content_length() {
    let prefix = r#"{"errorcode":0,"name":""#;
    let suffix = "\"}";
    for size in [MAX_RESPONSE_BYTES, MAX_RESPONSE_BYTES + 1] {
        let body = format!(
            "{prefix}{}{suffix}",
            "x".repeat(size - prefix.len() - suffix.len())
        );
        for reply in [
            http(200, &body),
            format!(
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{body}\r\n0\r\n\r\n",
                body.len()
            ),
        ] {
            let mut mock = Mock::start(vec![("/status/boxNameGet", reply, Duration::ZERO)]).await;
            let result = NasneClient::new(&mock.origin)
                .unwrap()
                .get_device_name()
                .await;
            if size == MAX_RESPONSE_BYTES {
                assert!(result.is_ok());
            } else {
                assert!(matches!(result, Err(Error::ResponseTooLarge)));
            }
            mock.finish().await;
        }
    }
}

#[tokio::test]
async fn times_out_on_headers_and_a_stalled_body() {
    for reply in [
        None,
        Some("HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{"),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = NasneClient::with_timeout(
            &format!("http://{}", listener.local_addr().unwrap()),
            Duration::from_millis(50),
        )
        .unwrap();
        let task = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            if let Some(reply) = reply {
                stream.write_all(reply.as_bytes()).await.unwrap();
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
            drop(stream);
        });
        assert!(matches!(
            client.get_device_name().await,
            Err(Error::Timeout)
        ));
        task.abort();
    }
}

#[tokio::test]
async fn reports_connection_failure_without_leaking_address_or_payload() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let error = NasneClient::new(&origin)
        .unwrap()
        .get_device_name()
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Transport));
    assert!(!format!("{error:?} {error}").contains("127.0.0.1"));
    let mut mock = Mock::json(
        "/status/boxNameGet",
        r#"{"errorcode":0,"name":{"secret":"private"}}"#,
    )
    .await;
    let error = NasneClient::new(&mock.origin)
        .unwrap()
        .get_device_name()
        .await
        .unwrap_err();
    assert!(!format!("{error:?} {error}").contains("private"));
    mock.finish().await;
}

#[test]
fn rejects_unsafe_configuration_without_network_access() {
    for origin in [
        "",
        "nasne.example",
        "https://nasne.example",
        "file:///tmp/test",
        "http://user:secret@nasne.example",
        "http://nasne.example/status",
        "http://nasne.example/?id=1",
        "http://nasne.example/#fragment",
        "http://nasne.example:0",
    ] {
        assert!(matches!(
            NasneClient::new(origin),
            Err(Error::InvalidConfiguration(_))
        ));
    }
    for timeout in [Duration::ZERO, Duration::from_secs(61)] {
        assert!(matches!(
            NasneClient::with_timeout("http://nasne.example", timeout),
            Err(Error::InvalidConfiguration(_))
        ));
    }
}
