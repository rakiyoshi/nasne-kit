use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Read,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::read::ZlibDecoder;
use serde::Deserialize;
use sha1::{Digest, Sha1};

use crate::{Channel, Error, NasneClient, Program};

const MAX_EPG_BYTES: usize = 8 * 1024 * 1024;
const MAX_INFLATED_BYTES: usize = 16 * 1024 * 1024;
const MAX_EVENTS: usize = 32_768;
const EPG_PATH: &str = "/chEpg/EPGGet";

impl NasneClient {
    /// Reads the stored guide. The POST queries EPG data; it changes no settings.
    pub async fn get_program_guide(&self, channels: &[Channel]) -> Result<Vec<Program>, Error> {
        if channels.is_empty() {
            return Ok(Vec::new());
        }
        if channels.len() > 256
            || channels
                .iter()
                .any(|ch| ch.broadcasting_type != channels[0].broadcasting_type)
        {
            return Err(Error::InvalidConfiguration("invalid guide channel set"));
        }
        let mut url = self
            .origin
            .join("/status/EPGVersionInfoGet")
            .map_err(|_| Error::Transport)?;
        url.query_pairs_mut().append_pair(
            "broadcastingType",
            &channels[0].broadcasting_type.to_string(),
        );
        let version = self.bytes(self.http.get(url), 128 * 1024).await?;
        let body = guide_request(&version, channels)?;
        if body.len() == 8 {
            return Ok(Vec::new());
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Network {
            mac_addr: String,
        }
        let network: Network = self.get("networkIfInfoGet", None).await?;
        let mac = network.mac_addr.replace(':', "");
        if mac.len() != 12 || !mac.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::InvalidResponse("invalid network identity"));
        }
        let token = guide_token(&mac[6..], &body);
        let url = self.origin.join(EPG_PATH).map_err(|_| Error::Transport)?;
        let raw = self
            .bytes(
                self.http
                    .post(url)
                    .timeout(self.guide_timeout)
                    .header("Content-Type", "application/binary")
                    .header("X-DTVToken", token)
                    .body(body),
                MAX_EPG_BYTES,
            )
            .await?;
        decode_guide(&raw, channels)
    }
}

fn invalid() -> Error {
    Error::InvalidResponse("invalid EPG data")
}
fn u16_at(bytes: &[u8], offset: usize) -> Result<u16, Error> {
    let pair = bytes.get(offset..offset + 2).ok_or_else(invalid)?;
    Ok(u16::from_be_bytes([pair[0], pair[1]]))
}

fn guide_request(version: &[u8], channels: &[Channel]) -> Result<Vec<u8>, Error> {
    if version.len() < 12 {
        return Err(invalid());
    }
    let count = usize::from(u16_at(version, 8)?);
    if count > 256 {
        return Err(invalid());
    }
    let wanted: HashSet<_> = channels
        .iter()
        .filter(|ch| ch.service_type != Some(192))
        .map(Channel::key)
        .collect();
    let mut seen = HashSet::new();
    let mut body = vec![0; 8];
    let mut cursor = 12;
    let mut records = 0;
    while cursor < version.len() && (count == 0 || records < count) {
        let key = (
            u16_at(version, cursor)?,
            u16_at(version, cursor + 2)?,
            u16_at(version, cursor + 4)?,
        );
        let flags = u16_at(version, cursor + 6)?;
        if flags & !0xe000 != 0 || records >= 256 {
            return Err(invalid());
        }
        let length = 8
            + 68 * ((flags & 0x8000 != 0) as usize + (flags & 0x4000 != 0) as usize)
            + if flags & 0x2000 != 0 { 4 } else { 0 };
        version.get(cursor..cursor + length).ok_or_else(invalid)?;
        if flags != 0 && wanted.contains(&key) && seen.insert(key) {
            body.extend(key.0.to_be_bytes());
            body.extend(key.1.to_be_bytes());
            body.extend(key.2.to_be_bytes());
            body.extend([0, 0]);
            body.extend([if flags & 0x8000 != 0 { 255 } else { 0 }; 8]);
            body.extend([if flags & 0x6000 != 0 { 255 } else { 0 }; 8]);
        }
        cursor += length;
        records += 1;
    }
    if cursor != version.len() || (count != 0 && records != count) {
        return Err(invalid());
    }
    body[4..6].copy_from_slice(&(seen.len() as u16).to_be_bytes());
    Ok(body)
}

fn guide_token(pin: &str, body: &[u8]) -> String {
    let mut hash = Sha1::new();
    hash.update(pin.as_bytes());
    hash.update(EPG_PATH.as_bytes());
    hash.update(&body[..body.len().min(256)]);
    STANDARD.encode(hash.finalize())
}

fn crc(bytes: &[u8]) -> u32 {
    let mut value = u32::MAX;
    for &byte in bytes {
        value ^= u32::from(byte) << 24;
        for _ in 0..8 {
            value = if value & 0x80000000 != 0 {
                (value << 1) ^ 0x04c11db7
            } else {
                value << 1
            };
        }
    }
    value
}

#[derive(Default)]
struct Event {
    program: Program,
    extended: BTreeMap<u8, String>,
}

fn decode_guide(raw: &[u8], channels: &[Channel]) -> Result<Vec<Program>, Error> {
    if raw.len() > MAX_EPG_BYTES {
        return Err(Error::ResponseTooLarge);
    }
    let compressed: Vec<_> = raw.iter().map(|byte| byte ^ 0x9d).collect();
    let mut decoder = ZlibDecoder::new(compressed.as_slice());
    let mut plain = Vec::new();
    decoder
        .by_ref()
        .take(MAX_INFLATED_BYTES as u64 + 1)
        .read_to_end(&mut plain)
        .map_err(|_| invalid())?;
    if plain.len() > MAX_INFLATED_BYTES {
        return Err(Error::ResponseTooLarge);
    }
    if decoder.total_in() != compressed.len() as u64 {
        return Err(invalid());
    }
    let known: HashMap<_, _> = channels.iter().map(|ch| (ch.key(), ch)).collect();
    let mut events: BTreeMap<_, Event> = BTreeMap::new();
    let mut cursor = 0;
    let mut sections = 0;
    while cursor + 12 <= plain.len() {
        let table = plain[cursor];
        if !(0x4e..=0x6f).contains(&table) {
            cursor += 1;
            continue;
        }
        let key = (
            u16_at(&plain, cursor + 10)?,
            u16_at(&plain, cursor + 8)?,
            u16_at(&plain, cursor + 3)?,
        );
        let Some(channel) = known.get(&key) else {
            cursor += 1;
            continue;
        };
        if table >= 0x60 && channel.broadcasting_type == 2 {
            cursor += 1;
            continue;
        }
        let length = usize::from(u16_at(&plain, cursor + 1)? & 0xfff) + 3;
        let section = plain.get(cursor..cursor + length).ok_or_else(invalid)?;
        if length < 18 || crc(section) != 0 {
            return Err(invalid());
        }
        parse_section(section, channel, &mut events)?;
        if events.len() > MAX_EVENTS {
            return Err(Error::ResponseTooLarge);
        }
        cursor += length;
        sections += 1;
    }
    if sections == 0 {
        return Err(invalid());
    }
    events
        .into_values()
        .map(|mut entry| {
            let mut text = entry.program.description.take().unwrap_or_default();
            for part in entry.extended.into_values() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&part);
            }
            if !text.is_empty() {
                entry.program.description = Some(text);
            }
            entry.program.validate()?;
            Ok(entry.program)
        })
        .collect()
}

type EventKey = ((u16, u16, u16), u16, Option<i64>);

fn parse_section(
    section: &[u8],
    channel: &Channel,
    events: &mut BTreeMap<EventKey, Event>,
) -> Result<(), Error> {
    let mut cursor = 14;
    let end = section.len() - 4;
    while cursor < end {
        let header = section
            .get(cursor..cursor + 12)
            .filter(|_| cursor + 12 <= end)
            .ok_or_else(invalid)?;
        let id = u16_at(header, 0)?;
        let start = if header[2..7] == [255; 5] {
            None
        } else {
            let day = i64::from(u16_at(header, 2)?) - 40587;
            Some(
                day * 86400
                    + i64::from(bcd(header[4], 23)?) * 3600
                    + i64::from(bcd(header[5], 59)?) * 60
                    + i64::from(bcd(header[6], 59)?)
                    - 9 * 3600,
            )
        };
        let duration = if header[7..10] == [255; 3] {
            None
        } else {
            Some(bcd(header[7], 99)? * 3600 + bcd(header[8], 59)? * 60 + bcd(header[9], 59)?)
        };
        let size = usize::from(u16_at(header, 10)? & 0xfff);
        let descriptors = section
            .get(cursor + 12..cursor + 12 + size)
            .filter(|_| cursor + 12 + size <= end)
            .ok_or_else(invalid)?;
        let entry = events
            .entry((channel.key(), id, start))
            .or_insert_with(|| Event {
                program: Program {
                    id: format!(
                        "{}:{}:{}:{}:{}",
                        channel.network_id,
                        channel.transport_stream_id,
                        channel.service_id,
                        id,
                        start
                            .map(|v| v.to_string())
                            .unwrap_or_else(|| "unknown".into())
                    ),
                    start_time: start,
                    duration_seconds: duration,
                    channel_name: channel.name.clone(),
                    channel_number: channel.channel_number,
                    broadcasting_type: Some(channel.broadcasting_type),
                    network_id: Some(u32::from(channel.network_id)),
                    transport_stream_id: Some(u32::from(channel.transport_stream_id)),
                    service_id: Some(u32::from(channel.service_id)),
                    event_id: Some(u32::from(id)),
                    ..Default::default()
                },
                ..Default::default()
            });
        parse_descriptors(descriptors, entry)?;
        cursor += 12 + size;
    }
    Ok(())
}

fn bcd(byte: u8, max: u32) -> Result<u32, Error> {
    let value = u32::from(byte >> 4) * 10 + u32::from(byte & 15);
    if byte >> 4 > 9 || byte & 15 > 9 || value > max {
        return Err(invalid());
    }
    Ok(value)
}

fn text(bytes: &[u8]) -> String {
    arib::text::Decoder::with_drcs_mapping(arib::text::DrcsMapping::Replacement)
        .decode(bytes)
        .trim()
        .to_string()
}

fn parse_descriptors(mut bytes: &[u8], event: &mut Event) -> Result<(), Error> {
    while !bytes.is_empty() {
        let size = usize::from(*bytes.get(1).ok_or_else(invalid)?);
        let data = bytes.get(2..2 + size).ok_or_else(invalid)?;
        match bytes[0] {
            0x4d => {
                let name_length = usize::from(*data.get(3).ok_or_else(invalid)?);
                let title = data.get(4..4 + name_length).ok_or_else(invalid)?;
                let length = usize::from(*data.get(4 + name_length).ok_or_else(invalid)?);
                let description = data
                    .get(5 + name_length..5 + name_length + length)
                    .ok_or_else(invalid)?;
                event.program.title.get_or_insert_with(|| text(title));
                event
                    .program
                    .description
                    .get_or_insert_with(|| text(description));
            }
            0x4e => {
                let item_size = usize::from(*data.get(4).ok_or_else(invalid)?);
                let mut items = data.get(5..5 + item_size).ok_or_else(invalid)?;
                let mut lines = Vec::new();
                while !items.is_empty() {
                    let label_len = usize::from(items[0]);
                    let label = text(items.get(1..1 + label_len).ok_or_else(invalid)?);
                    let value_len = usize::from(*items.get(1 + label_len).ok_or_else(invalid)?);
                    let value = text(
                        items
                            .get(2 + label_len..2 + label_len + value_len)
                            .ok_or_else(invalid)?,
                    );
                    if label == "番組名"
                        && !value.is_empty()
                        && event
                            .program
                            .title
                            .as_ref()
                            .is_none_or(|title| title.is_empty())
                    {
                        event.program.title = Some(value.clone());
                    }
                    if !label.is_empty() {
                        lines.push(format!("{label}: {value}"));
                    } else {
                        lines.push(value);
                    }
                    items = &items[2 + label_len + value_len..];
                }
                let length = usize::from(*data.get(5 + item_size).ok_or_else(invalid)?);
                lines.push(text(
                    data.get(6 + item_size..6 + item_size + length)
                        .ok_or_else(invalid)?,
                ));
                event
                    .extended
                    .entry(data[0] >> 4)
                    .or_insert_with(|| lines.join("\n"));
            }
            0x54 => {
                if data.len() % 2 != 0 {
                    return Err(invalid());
                }
                for pair in data.as_chunks::<2>().0 {
                    let genre = u32::from(pair[0] >> 4);
                    if !event.program.genres.contains(&genre) {
                        event.program.genres.push(genre);
                    }
                }
            }
            _ => {}
        }
        bytes = &bytes[2 + size..];
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::Duration;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[tokio::test]
    async fn explicit_deadline_still_bounds_a_stalled_epg_read() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = NasneClient::with_timeout(
            &format!("http://{}", listener.local_addr().unwrap()),
            Duration::from_millis(100),
        )
        .unwrap();
        let task =
            tokio::spawn(async move {
                let replies: [&[u8]; 3] = [
                    include_bytes!("../../../tests/fixtures/programs/synthetic-version.bin"),
                    br#"{"errorcode":0,"macAddr":"02:00:00:12:34:56"}"#,
                    b"",
                ];
                for (index, body) in replies.into_iter().enumerate() {
                    let (mut stream, _) = listener.accept().await.unwrap();
                    let mut headers = Vec::new();
                    while !headers.ends_with(b"\r\n\r\n") {
                        headers.push(stream.read_u8().await.unwrap());
                    }
                    if index == 2 {
                        assert!(headers.starts_with(b"POST /chEpg/EPGGet "));
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                    stream.write_all(format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                ).as_bytes()).await.unwrap();
                    stream.write_all(body).await.unwrap();
                }
            });
        assert!(matches!(
            client.get_program_guide(&channels()).await,
            Err(Error::Timeout)
        ));
        task.abort();
    }

    fn encode(plain: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(plain).unwrap();
        encoder
            .finish()
            .unwrap()
            .iter()
            .map(|byte| byte ^ 0x9d)
            .collect()
    }
    fn channels() -> Vec<Channel> {
        (101..=102)
            .map(|id| Channel {
                broadcasting_type: 2,
                network_id: 102,
                transport_stream_id: 12,
                service_id: id,
                service_type: Some(1),
                name: Some("Synthetic".into()),
                channel_number: None,
            })
            .collect()
    }
    #[test]
    fn parses_independently_generated_eit_and_requests_known_services() {
        let channels = channels();
        let raw = include_bytes!("../../../tests/fixtures/programs/synthetic-guide.bin");
        let programs = decode_guide(raw, &channels).unwrap();
        assert_eq!(programs.len(), 384);
        assert!(
            programs
                .iter()
                .any(|p| p.title.as_deref() == Some("Guide program 00 1"))
        );
        assert!(
            programs
                .iter()
                .all(|p| p.duration_seconds == Some(3600) && p.genres == [8])
        );
        let version = include_bytes!("../../../tests/fixtures/programs/synthetic-version.bin");
        let request = guide_request(version, &channels).unwrap();
        assert_eq!(request.len(), 56);
        assert_eq!(&request[4..6], &[0, 2]);
        assert_eq!(&request[8..16], &[0, 102, 0, 12, 0, 101, 0, 0]);
        assert_eq!(&request[16..32], &[255; 16]);
        for end in [0, 1, 11, 12, 20, version.len() - 1] {
            assert!(guide_request(&version[..end], &channels).is_err());
        }
        let mut corrupt = raw.to_vec();
        corrupt[4] ^= 1;
        assert!(decode_guide(&corrupt, &channels).is_err());
    }
    #[test]
    fn token_uses_only_first_256_bytes_and_crc_matches_standard_vector() {
        assert_eq!(crc(b"123456789"), 0x0376e6e7);
        let body = vec![1; 300];
        assert_eq!(
            guide_token("123abc", &body),
            guide_token("123abc", &body[..256])
        );
        assert_ne!(
            guide_token("123abc", &body[..255]),
            guide_token("123abc", &body)
        );
    }
    #[test]
    fn malformed_bcd_and_descriptors_fail_without_panics() {
        for byte in [0xfa, 0x6a, 0xff] {
            assert!(bcd(byte, 59).is_err());
        }
        assert_eq!(bcd(0x59, 59).unwrap(), 59);
        for bytes in [&[0x4d][..], &[0x4d, 1, 0], &[0x4e, 1, 0], &[0x54, 1, 0]] {
            assert!(parse_descriptors(bytes, &mut Event::default()).is_err());
        }
    }

    #[test]
    fn decodes_japanese_text_and_uses_extended_title_when_short_title_is_empty() {
        assert_eq!(text(b"\x1b$BF|K\\8l$NHVAH\x1b(B"), "日本語の番組");
        let label = b"\x1b$BHVAHL>\x1b(B";
        let value = b"\x0eFallback title";
        let mut item = vec![label.len() as u8];
        item.extend(label);
        item.push(value.len() as u8);
        item.extend(value);
        let mut data = vec![0, b'j', b'p', b'n', item.len() as u8];
        data.extend(item);
        data.push(0);
        let mut descriptors = vec![0x4d, 5, b'j', b'p', b'n', 0, 0, 0x4e, data.len() as u8];
        descriptors.extend(data);
        let mut event = Event::default();
        parse_descriptors(&descriptors, &mut event).unwrap();
        assert_eq!(event.program.title.as_deref(), Some("Fallback title"));
    }

    #[test]
    fn rejects_crc_corruption_truncated_sections_and_excessive_inflation() {
        let raw = include_bytes!("../../../tests/fixtures/programs/synthetic-guide.bin");
        let compressed: Vec<_> = raw.iter().map(|byte| byte ^ 0x9d).collect();
        let mut plain = Vec::new();
        ZlibDecoder::new(compressed.as_slice())
            .read_to_end(&mut plain)
            .unwrap();
        let length = usize::from(u16_at(&plain, 1).unwrap() & 0xfff) + 3;
        let mut broken = plain[..length].to_vec();
        broken[14] ^= 1;
        assert!(decode_guide(&encode(&broken), &channels()).is_err());
        let mut truncated = plain[..length].to_vec();
        truncated.extend_from_slice(&plain[..14]);
        assert!(decode_guide(&encode(&truncated), &channels()).is_err());
        assert!(matches!(
            decode_guide(&encode(&vec![0; MAX_INFLATED_BYTES + 1]), &channels()),
            Err(Error::ResponseTooLarge)
        ));

        let mut unknown = plain[..length].to_vec();
        unknown[16..21].fill(255);
        unknown[21..24].fill(255);
        let checksum = crc(&unknown[..length - 4]);
        unknown[length - 4..].copy_from_slice(&checksum.to_be_bytes());
        let program = decode_guide(&encode(&unknown), &channels())
            .unwrap()
            .remove(0);
        assert_eq!(program.start_time, None);
        assert_eq!(program.duration_seconds, None);
    }
}
