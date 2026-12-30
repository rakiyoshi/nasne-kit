use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use connectrpc::Server;
use nasne_api::{Config, DeviceConfig, service};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::{Notify, Semaphore},
    task::JoinHandle,
};

const TOKEN: &str = "synthetic-test-token-00000000000000";
// The committed binary fixture starts at midnight JST on 2026-12-18.
const START: i64 = 1_797_519_600;

struct Device {
    origin: String,
    reads: Arc<AtomicUsize>,
    fail_next: Arc<AtomicBool>,
    /// Band whose channel list fails, or zero.
    fail_band: Arc<AtomicUsize>,
    revision: Arc<AtomicUsize>,
    responses: Arc<Semaphore>,
    started: Arc<Notify>,
    task: JoinHandle<()>,
}

impl Device {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let reads = Arc::new(AtomicUsize::new(0));
        let count = reads.clone();
        let fail_next = Arc::new(AtomicBool::new(false));
        let failure = fail_next.clone();
        let fail_band = Arc::new(AtomicUsize::new(0));
        let failed_band = fail_band.clone();
        let revision = Arc::new(AtomicUsize::new(0));
        let version = revision.clone();
        let responses = Arc::new(Semaphore::new(1));
        let gate = responses.clone();
        let started = Arc::new(Notify::new());
        let notify = started.clone();
        let task = tokio::spawn(async move {
            loop {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut headers = Vec::new();
                while !headers.ends_with(b"\r\n\r\n") {
                    headers.push(stream.read_u8().await.unwrap());
                    assert!(headers.len() < 8192);
                }
                let headers = String::from_utf8(headers).unwrap();
                let length = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                assert!(length < 8192);
                stream.read_exact(&mut vec![0; length]).await.unwrap();
                let path = headers.split_whitespace().nth(1).unwrap();
                let mut status = 200;
                let failed = failed_band.load(Ordering::SeqCst);
                let body: Vec<u8> = if failed != 0
                    && path == format!("/status/channelListGet?broadcastingType={failed}")
                {
                    status = 503;
                    b"private-device-detail".to_vec()
                } else if path.starts_with("/status/channelListGet?") {
                    json!({"errorcode":0,"channel":(101..=102).map(|id| json!({
                        "networkId":102,"transportStreamId":12,"serviceId":id,"serviceType":1,
                        "serviceName":format!("Revision {}", version.load(Ordering::SeqCst))
                    })).collect::<Vec<_>>()})
                    .to_string()
                    .into_bytes()
                } else if path.starts_with("/status/EPGVersionInfoGet?") {
                    include_bytes!("../../../tests/fixtures/programs/synthetic-version.bin")
                        .to_vec()
                } else if path == "/status/networkIfInfoGet" {
                    br#"{"errorcode":0,"macAddr":"02:00:00:12:34:56"}"#.to_vec()
                } else {
                    assert_eq!(path, "/chEpg/EPGGet");
                    count.fetch_add(1, Ordering::SeqCst);
                    notify.notify_one();
                    gate.acquire().await.unwrap().forget();
                    if failure.swap(false, Ordering::SeqCst) {
                        status = 503;
                        Vec::new()
                    } else {
                        include_bytes!("../../../tests/fixtures/programs/synthetic-guide.bin")
                            .to_vec()
                    }
                };
                let reply = format!(
                    "HTTP/1.1 {status} Mock\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
                let _ = stream.write_all(&body).await;
            }
        });
        Self {
            origin,
            reads,
            fail_next,
            fail_band,
            revision,
            responses,
            started,
            task,
        }
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

    async fn wait_for_read(&self, count: usize) {
        tokio::time::timeout(Duration::from_secs(1), async {
            while self.reads() < count {
                self.started.notified().await;
            }
        })
        .await
        .unwrap();
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Api {
    origin: String,
    http: reqwest::Client,
    task: JoinHandle<Result<(), Box<dyn std::error::Error + Send + Sync>>>,
}

impl Api {
    async fn start(devices: &[(&str, &Device)]) -> Self {
        let config = Config::from_devices(
            devices
                .iter()
                .map(|(id, device)| DeviceConfig::new(id, &device.origin).unwrap())
                .collect(),
            TOKEN,
        )
        .unwrap();
        let server = Server::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", server.local_addr().unwrap());
        let task = tokio::spawn(server.serve_with_service(service(config)));
        Self {
            origin,
            task,
            http: reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(10))
                .build()
                .unwrap(),
        }
    }

    async fn guide(&self, device: &str, band: u32, start: i64) -> (u16, Value) {
        let response = self.http.post(format!("{}/nasne.v1.ProgramService/GetProgramGuide", self.origin))
            .bearer_auth(TOKEN)
            .header("connect-protocol-version", "1")
            .json(&json!({"deviceId":device,"broadcastingType":band,"startTime":start.to_string(),"endTime":(start + 14400).to_string()}))
            .send().await.unwrap();
        (response.status().as_u16(), response.json().await.unwrap())
    }

    async fn search(&self, mut body: Value) -> (u16, Value) {
        body["deviceId"] = json!("one");
        let response = self
            .http
            .post(format!(
                "{}/nasne.v1.ProgramService/SearchPrograms",
                self.origin
            ))
            .bearer_auth(TOKEN)
            .header("connect-protocol-version", "1")
            .json(&body)
            .send()
            .await
            .unwrap();
        (response.status().as_u16(), response.json().await.unwrap())
    }
}

impl Drop for Api {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[tokio::test]
async fn concurrent_windows_and_dates_share_one_full_guide_fetch() {
    let device = Device::start().await;
    let api = Api::start(&[("one", &device)]).await;
    let (first, next) = tokio::join!(
        api.guide("one", 2, START),
        api.guide("one", 2, START + 14400)
    );
    assert_eq!(first.0, 200);
    assert_eq!(next.0, 200);
    assert_eq!(first.1["programs"].as_array().unwrap().len(), 8);
    assert_eq!(next.1["programs"].as_array().unwrap().len(), 8);
    assert_ne!(first.1["programs"][0]["id"], next.1["programs"][0]["id"]);
    assert_eq!(device.reads(), 1);
    assert_eq!(api.guide("one", 2, START).await, first);
    assert_eq!(api.guide("one", 2, START + 86400).await.0, 200);
    device.wait_for_read(2).await;
    assert_eq!(api.guide("one", 2, START).await, first);
    assert_eq!(device.reads(), 2);
}

#[tokio::test]
async fn serves_cached_data_while_revalidating_and_publishes_changed_data() {
    let device = Device::start().await;
    let api = Api::start(&[("one", &device)]).await;
    let original = api.guide("one", 2, START).await;
    device.revision.store(1, Ordering::SeqCst);
    assert_eq!(api.guide("one", 2, START).await, original);
    device.wait_for_read(2).await;
    assert_eq!(api.guide("one", 2, START).await, original);
    assert_eq!(device.reads(), 2);
    device.responses.add_permits(1);
    tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            let updated = api.guide("one", 2, START).await;
            if updated.1["channels"][0]["name"] == "Revision 1" {
                assert_eq!(updated.1["programs"][0]["channelName"], "Revision 1");
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn failed_revalidation_preserves_cached_data_and_can_be_retried() {
    let device = Device::start().await;
    let api = Api::start(&[("one", &device)]).await;
    let original = api.guide("one", 2, START).await;
    device.fail_next.store(true, Ordering::SeqCst);
    assert_eq!(api.guide("one", 2, START).await, original);
    device.wait_for_read(2).await;
    device.responses.add_permits(1);
    tokio::time::timeout(Duration::from_secs(1), async {
        while device.reads() < 3 {
            assert_eq!(api.guide("one", 2, START).await, original);
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(api.guide("one", 2, START).await, original);
    assert_eq!(device.reads(), 3);
}

#[tokio::test]
async fn devices_and_broadcast_bands_have_separate_cache_entries() {
    let first = Device::start().await;
    let second = Device::start().await;
    let api = Api::start(&[("one", &first), ("two", &second)]).await;
    assert_eq!(api.guide("one", 2, START).await.0, 200);
    first.responses.add_permits(1);
    assert_eq!(api.guide("one", 3, START).await.0, 200);
    first.responses.add_permits(1);
    assert_eq!(api.guide("one", 4, START).await.0, 200);
    assert_eq!(api.guide("two", 2, START).await.0, 200);
    assert_eq!(first.reads(), 3);
    assert_eq!(second.reads(), 1);
}

#[tokio::test]
async fn searches_every_band_in_a_stable_order_with_bounded_pages() {
    let device = Device::start().await;
    device.responses.add_permits(2);
    let api = Api::start(&[("one", &device)]).await;
    // Two channels in three bands broadcast "Guide program 00" on eight days.
    let mut found = Vec::new();
    let mut offset = 0;
    for expected in [20, 20, 8] {
        let (status, page) = api
            .search(json!({"query":"ＧＵＩＤＥ　００","offset":offset,"pageSize":20}))
            .await;
        assert_eq!(status, 200, "{page}");
        assert_eq!(page["totalCount"], 48);
        assert!(page.get("unavailableBroadcastingTypes").is_none());
        let programs = page["programs"].as_array().unwrap();
        assert_eq!(programs.len(), expected);
        found.extend(programs.iter().map(|p| {
            assert!(p["title"].as_str().unwrap().starts_with("Guide program 00"));
            (
                p["startTime"].as_str().unwrap().parse::<i64>().unwrap(),
                p["broadcastingType"].as_u64().unwrap(),
                p["serviceId"].as_u64().unwrap(),
            )
        }));
        offset = page["nextOffset"].as_u64().unwrap_or(0);
    }
    assert_eq!(offset, 0);
    let expected: Vec<_> = (0..8)
        .flat_map(|day| {
            (2..=4).flat_map(move |band| {
                (101..=102).map(move |service| (START + day * 86400, band, service))
            })
        })
        .collect();
    assert_eq!(found, expected);
    // Pages of one search do not make the device send its guide again.
    assert_eq!(device.reads(), 3);

    // The default page size matches the other lists, and later offsets are empty.
    let (_, page) = api.search(json!({"query":"guide"})).await;
    assert_eq!(page["programs"].as_array().unwrap().len(), 32);
    let (_, page) = api.search(json!({"query":"guide","offset":5000})).await;
    assert_eq!(page["totalCount"], 1152);
    assert!(page.get("programs").is_none() && page.get("nextOffset").is_none());
}

#[tokio::test]
async fn search_filters_by_band_channel_and_absolute_time() {
    let device = Device::start().await;
    let api = Api::start(&[("one", &device)]).await;
    let (_, page) = api
        .search(json!({"query":"description","broadcastingTypes":[3,3],"serviceId":102,
            // 2026-12-19T00:30:00+09:00 to 02:00:00+09:00
            "startTime":(START + 86400 + 1800).to_string(),"endTime":(START + 86400 + 7200).to_string()}))
        .await;
    // The program that is on air at the start of the interval overlaps it.
    let programs = page["programs"].as_array().unwrap();
    assert_eq!(page["totalCount"], 2);
    for (program, hour) in programs.iter().zip(0..) {
        assert_eq!(
            program["startTime"],
            (START + 86400 + hour * 3600).to_string()
        );
        assert_eq!(program["broadcastingType"], 3);
        assert_eq!(program["serviceId"], 102);
        assert_eq!(program["networkId"], 102);
        assert_eq!(program["transportStreamId"], 12);
        assert_eq!(program["durationSeconds"], 3600);
        assert!(program["eventId"].is_u64());
    }
    // Only the selected band was read.
    assert_eq!(device.reads(), 1);
}

#[tokio::test]
async fn search_names_unread_bands_and_fails_when_none_could_be_read() {
    let device = Device::start().await;
    device.responses.add_permits(1);
    device.fail_band.store(4, Ordering::SeqCst);
    let api = Api::start(&[("one", &device)]).await;
    let (status, page) = api.search(json!({"query":"guide 00"})).await;
    assert_eq!(status, 200);
    assert_eq!(page["totalCount"], 32);
    assert_eq!(page["unavailableBroadcastingTypes"], json!([4]));
    // An empty result still says that a band is missing.
    let (_, page) = api.search(json!({"query":"no such program"})).await;
    assert!(page.get("totalCount").is_none());
    assert_eq!(page["unavailableBroadcastingTypes"], json!([4]));

    let (status, error) = api
        .search(json!({"query":"guide 00","broadcastingTypes":[4]}))
        .await;
    assert_eq!((status, &error["code"]), (503, &json!("unavailable")));
    assert!(!error.to_string().contains("private-device-detail"));

    device.fail_band.store(0, Ordering::SeqCst);
    device.responses.add_permits(1);
    let (_, page) = api.search(json!({"query":"guide 00"})).await;
    assert_eq!(page["totalCount"], 48);
    assert!(page.get("unavailableBroadcastingTypes").is_none());
}

#[tokio::test]
async fn a_missing_band_waits_for_a_slow_refresh_instead_of_timing_out() {
    let device = Device::start().await;
    let api = Api::start(&[("one", &device)]).await;
    api.guide("one", 2, START).await;
    // This read starts a background refresh that stalls beyond the five-second
    // limit of the requests that a second band needs.
    api.guide("one", 2, START).await;
    device.wait_for_read(2).await;
    let release = async {
        tokio::time::sleep(Duration::from_millis(5500)).await;
        device.responses.add_permits(3);
    };
    let (found, ()) = tokio::join!(api.search(json!({"query":"guide 00"})), release);
    assert_eq!(found.0, 200);
    assert_eq!(found.1["totalCount"], 48);
}
