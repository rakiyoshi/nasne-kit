use nasne_sdk::{Error, NasneClient};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

async fn json_reply(body: &str) -> (NasneClient, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let body = body.to_string();
    let task = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(stream.read_u8().await.unwrap());
        }
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).await.unwrap();
        String::from_utf8(request).unwrap()
    });
    (
        NasneClient::new(&origin)
            .unwrap()
            .with_media_origin(&origin)
            .unwrap(),
        task,
    )
}

#[tokio::test]
async fn pages_preserve_opaque_ids_zero_values_offsets_and_missing_fields() {
    let body = r#"{"errorcode":0,"totalMatches":3,"numberReturned":1,"item":[{"id":"18446744073709551615","title":"Synthetic","startDateTime":"20261219003000","duration":0,"storageId":0,"conflictId":987}]}"#;
    let (client, task) = json_reply(body).await;
    let page = client.list_recordings(1, 1).await.unwrap();
    assert_eq!(page.total, 3);
    assert_eq!(page.next_offset, Some(2));
    assert_eq!(page.items[0].id, "18446744073709551615");
    assert_eq!(page.items[0].duration_seconds, Some(0));
    assert_eq!(page.items[0].storage_id, Some(0));
    assert_eq!(page.items[0].channel_name, None);
    assert_eq!(page.items[0].conflict_id, Some(987));
    let request = task.await.unwrap();
    assert!(request.starts_with("GET /recorded/titleListGet?"));
    assert!(request.contains("startingIndex=1"));
    assert!(request.contains("requestedCount=1"));
}

#[tokio::test]
async fn empty_pages_and_reservations_are_read_without_guessing_status() {
    let (client, task) = json_reply(r#"{"errorcode":0,"totalMatches":0,"numberReturned":0}"#).await;
    let result = client.list_reservations(0, 32).await.unwrap();
    assert!(result.items.is_empty());
    assert_eq!(result.next_offset, None);
    assert!(
        task.await
            .unwrap()
            .starts_with("GET /schedule/reservedListGet?")
    );
}

#[tokio::test]
async fn invalid_pagination_dates_and_identifiers_are_rejected() {
    for body in [
        r#"{"errorcode":0,"totalMatches":1,"numberReturned":0}"#,
        r#"{"errorcode":0,"totalMatches":1,"numberReturned":2,"item":[{"id":"a"}]}"#,
        r#"{"errorcode":0,"totalMatches":1,"numberReturned":1,"item":[{"id":""}]}"#,
        r#"{"errorcode":0,"totalMatches":2,"numberReturned":2,"item":[{"id":"a"},{"id":"a"}]}"#,
        r#"{"errorcode":0,"totalMatches":1,"numberReturned":1,"item":[{"id":"a","duration":-1}]}"#,
        r#"{"errorcode":0,"totalMatches":1,"numberReturned":1,"item":[{"id":"a","startDateTime":"20260230000000"}]}"#,
    ] {
        let (client, task) = json_reply(body).await;
        assert!(matches!(
            client.list_recordings(0, 32).await,
            Err(Error::InvalidResponse(_))
        ));
        task.await.unwrap();
    }
    let client =
        NasneClient::with_timeout("http://127.0.0.1:9", Duration::from_millis(20)).unwrap();
    for (offset, count) in [(0, 0), (0, 65), (1_000_001, 32)] {
        assert!(matches!(
            client.list_recordings(offset, count).await,
            Err(Error::InvalidConfiguration(_))
        ));
    }
}

#[tokio::test]
async fn channels_validate_identity_bounds_and_preserve_missing_names() {
    let (client, task) = json_reply(r#"{"errorcode":0,"number":1,"channel":[{"networkId":0,"transportStreamId":1,"serviceId":2}]}"#).await;
    let channels = client.list_channels(2).await.unwrap();
    assert_eq!(channels[0].key(), (0, 1, 2));
    assert_eq!(channels[0].name, None);
    assert!(
        task.await
            .unwrap()
            .starts_with("GET /status/channelListGet?broadcastingType=2 ")
    );
    assert!(matches!(
        client.list_channels(1).await,
        Err(Error::InvalidConfiguration(_))
    ));
    let (client, task) = json_reply(
        r#"{"errorcode":0,"channel":[{"networkId":0,"transportStreamId":1,"serviceId":65536}]}"#,
    )
    .await;
    assert!(matches!(
        client.list_channels(2).await,
        Err(Error::InvalidResponse(_))
    ));
    task.await.unwrap();
}
