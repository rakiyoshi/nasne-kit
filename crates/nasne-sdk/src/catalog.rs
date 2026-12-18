use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone};
use serde::Deserialize;

use crate::{Error, NasneClient};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    #[serde(skip)]
    pub broadcasting_type: u32,
    pub network_id: u16,
    pub transport_stream_id: u16,
    pub service_id: u16,
    pub service_type: Option<u32>,
    pub channel_number: Option<u32>,
    #[serde(rename = "serviceName")]
    pub name: Option<String>,
}

impl Channel {
    pub fn key(&self) -> (u16, u16, u16) {
        (self.network_id, self.transport_stream_id, self.service_id)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
    /// Absolute Unix seconds. Compact device dates are interpreted as JST.
    pub start_time: Option<i64>,
    pub duration_seconds: Option<u32>,
    pub channel_name: Option<String>,
    pub channel_number: Option<u32>,
    pub broadcasting_type: Option<u32>,
    pub network_id: Option<u32>,
    pub transport_stream_id: Option<u32>,
    pub service_id: Option<u32>,
    pub event_id: Option<u32>,
    pub storage_id: Option<u32>,
    pub genres: Vec<u32>,
    pub conflict_id: Option<i64>,
}

impl Program {
    pub(crate) fn validate(&self) -> Result<(), Error> {
        if self.id.is_empty()
            || self.id.len() > 128
            || self.title.as_ref().is_some_and(|s| s.len() > 1024)
            || self.description.as_ref().is_some_and(|s| s.len() > 16384)
            || self.channel_name.as_ref().is_some_and(|s| s.len() > 1024)
            || self.genres.len() > 16
        {
            return Err(Error::InvalidResponse("program fields exceed their limits"));
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct ProgramPage {
    pub items: Vec<Program>,
    pub total: u32,
    pub next_offset: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    title: Option<String>,
    description: Option<String>,
    start_date_time: Option<String>,
    duration: Option<u32>,
    channel_name: Option<String>,
    channel_number: Option<u32>,
    broadcasting_type: Option<u32>,
    service_id: Option<u32>,
    event_id: Option<u32>,
    storage_id: Option<u32>,
    #[serde(default)]
    genre: Vec<Genre>,
    conflict_id: Option<i64>,
}

#[derive(Deserialize)]
struct Genre {
    id: u32,
}

impl NasneClient {
    pub async fn list_channels(&self, broadcasting_type: u32) -> Result<Vec<Channel>, Error> {
        check_broadcast(broadcasting_type)?;
        #[derive(Deserialize)]
        struct Reply {
            channel: Vec<Channel>,
            number: Option<usize>,
        }
        let mut url = self
            .origin
            .join("/status/channelListGet")
            .map_err(|_| Error::Transport)?;
        url.query_pairs_mut()
            .append_pair("broadcastingType", &broadcasting_type.to_string());
        let reply: Reply = self.json(self.http.get(url)).await?;
        if reply.channel.len() > 256 || reply.number.is_some_and(|n| n != reply.channel.len()) {
            return Err(Error::InvalidResponse("invalid channel count"));
        }
        let mut seen = std::collections::HashSet::new();
        let mut channels = reply.channel;
        for channel in &mut channels {
            channel.broadcasting_type = broadcasting_type;
            if !seen.insert(channel.key()) || channel.name.as_ref().is_some_and(|s| s.len() > 1024)
            {
                return Err(Error::InvalidResponse("invalid channel identity or name"));
            }
        }
        Ok(channels)
    }

    pub async fn list_recordings(&self, offset: u32, count: u32) -> Result<ProgramPage, Error> {
        self.program_page("/recorded/titleListGet", offset, count)
            .await
    }

    pub async fn list_reservations(&self, offset: u32, count: u32) -> Result<ProgramPage, Error> {
        self.program_page("/schedule/reservedListGet", offset, count)
            .await
    }

    async fn program_page(
        &self,
        path: &str,
        offset: u32,
        count: u32,
    ) -> Result<ProgramPage, Error> {
        if !(1..=64).contains(&count) || offset > 1_000_000 {
            return Err(Error::InvalidConfiguration("invalid program page bounds"));
        }
        let mut url = self.media_origin.join(path).map_err(|_| Error::Transport)?;
        url.query_pairs_mut().extend_pairs([
            ("searchCriteria", "0"),
            ("filter", "0"),
            ("sortCriteria", "0"),
            ("startingIndex", &offset.to_string()),
            ("requestedCount", &count.to_string()),
            ("withDescriptionLong", "1"),
            ("withUserData", "0"),
        ]);
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Reply {
            item: Option<Vec<Item>>,
            total_matches: u32,
            number_returned: u32,
        }
        let reply: Reply = self.json(self.http.get(url)).await?;
        let items = reply.item.unwrap_or_default();
        let end = offset
            .checked_add(items.len() as u32)
            .ok_or(Error::InvalidResponse("page overflow"))?;
        if items.len() > count as usize
            || items.len() != reply.number_returned as usize
            || reply.total_matches > 1_000_000
            || (!items.is_empty() && end > reply.total_matches)
            || (items.is_empty() && offset < reply.total_matches)
        {
            return Err(Error::InvalidResponse("inconsistent program page"));
        }
        let mut seen = std::collections::HashSet::new();
        let items = items
            .into_iter()
            .map(|item| {
                let program = Program {
                    id: item.id,
                    title: item.title,
                    description: item.description,
                    start_time: item
                        .start_date_time
                        .as_deref()
                        .map(parse_device_time)
                        .transpose()?,
                    duration_seconds: item.duration,
                    channel_name: item.channel_name,
                    channel_number: item.channel_number,
                    broadcasting_type: item.broadcasting_type,
                    service_id: item.service_id,
                    event_id: item.event_id,
                    storage_id: item.storage_id,
                    genres: item.genre.into_iter().map(|g| g.id).collect(),
                    conflict_id: item.conflict_id,
                    ..Default::default()
                };
                program.validate()?;
                if !seen.insert(program.id.clone()) {
                    return Err(Error::InvalidResponse("duplicate program IDs"));
                }
                Ok(program)
            })
            .collect::<Result<_, _>>()?;
        Ok(ProgramPage {
            items,
            total: reply.total_matches,
            next_offset: (end < reply.total_matches).then_some(end),
        })
    }
}

pub(crate) fn check_broadcast(value: u32) -> Result<(), Error> {
    if !(2..=4).contains(&value) {
        return Err(Error::InvalidConfiguration(
            "broadcasting type must be 2, 3 or 4",
        ));
    }
    Ok(())
}

fn parse_device_time(value: &str) -> Result<i64, Error> {
    let parsed = DateTime::parse_from_rfc3339(value)
        .map(|d| d.timestamp())
        .or_else(|_| {
            NaiveDateTime::parse_from_str(value, "%Y%m%d%H%M%S").map(|d| {
                FixedOffset::east_opt(9 * 3600)
                    .unwrap()
                    .from_local_datetime(&d)
                    .unwrap()
                    .timestamp()
            })
        })
        .map_err(|_| Error::InvalidResponse("invalid program timestamp"))?;
    if !(0..=253402300799).contains(&parsed) {
        return Err(Error::InvalidResponse("program timestamp out of range"));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timestamps_preserve_offsets_and_reject_invalid_dates() {
        assert_eq!(
            parse_device_time("20261219003000").unwrap(),
            parse_device_time("2026-12-19T00:30:00+09:00").unwrap()
        );
        assert_eq!(
            parse_device_time("20261219003000").unwrap(),
            parse_device_time("2026-12-18T15:30:00Z").unwrap()
        );
        assert!(parse_device_time("20260230000000").is_err());
        assert!(parse_device_time("2026-12-18T15:30:00").is_err());
    }
}
