use std::collections::{HashMap, HashSet};

use chrono::{DateTime, FixedOffset, SecondsFormat};
use roxmltree::{Document, Node, ParsingOptions};

use crate::{Error, MAX_RESPONSE_BYTES, NasneClient};

const SERVICE: &str = "urn:schemas-xsrs-org:service:X_ScheduledRecording:2";
const SOAP: &str = "http://schemas.xmlsoap.org/soap/envelope/";
const XSRS: &str = "urn:schemas-xsrs-org:metadata-1-0/x_srs/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReservationCandidate {
    pub broadcasting_type: u32,
    pub network_id: u16,
    pub transport_stream_id: u16,
    pub service_id: u16,
    pub event_id: u32,
    pub start_time: i64,
    pub duration_seconds: u32,
}

impl ReservationCandidate {
    pub fn validate(&self) -> Result<(), Error> {
        crate::catalog::check_broadcast(self.broadcasting_type)?;
        if !(0..=253402214399).contains(&self.start_time)
            || !(1..=86400).contains(&self.duration_seconds)
            || self.event_id == 0
            || self.event_id > u32::from(u16::MAX)
        {
            return Err(Error::InvalidConfiguration("invalid reservation program"));
        }
        Ok(())
    }
}

/// A recognized `scheduledConditionID` rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recurrence {
    Once,
    Daily,
    MondayToFriday,
    MondayToSaturday,
    Weekly,
}

impl Recurrence {
    /// Returns `None` for an unrecognized rule, which must not be treated as one-off.
    pub fn from_condition_id(value: &str) -> Option<Self> {
        Some(match value {
            "1" => Self::Once,
            "d" => Self::Daily,
            "w15" => Self::MondayToFriday,
            "w16" => Self::MondayToSaturday,
            "w1" | "w2" | "w3" | "w4" | "w5" | "w6" | "w7" => Self::Weekly,
            _ => return None,
        })
    }

    /// The rule as the device lists it. Weekly rules number the JST weekday of
    /// `start_time` from Monday (1) to Sunday (7).
    pub fn condition_id(self, start_time: i64) -> String {
        match self {
            Self::Once => "1".into(),
            Self::Daily => "d".into(),
            Self::MondayToFriday => "w15".into(),
            Self::MondayToSaturday => "w16".into(),
            Self::Weekly => {
                // Unix day 0 was a Thursday.
                let days = start_time.saturating_add(9 * 3600).div_euclid(86400);
                format!("w{}", (days + 3).rem_euclid(7) + 1)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reservation {
    pub id: String,
    pub broadcasting_type: u32,
    pub service_id: u16,
    /// Start of the next occurrence for a recurring reservation.
    pub start_time: i64,
    pub duration_seconds: u32,
    /// Absent for reservations without a supported program matching identity.
    pub program: Option<ReservationCandidate>,
    pub condition_id: String,
    pub recording: Option<bool>,
    pub quality: u32,
    pub destination: String,
}

pub fn valid_reservation_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 20
        && value.bytes().all(|b| b.is_ascii_digit())
        && value.parse::<u64>().is_ok()
}

fn invalid() -> Error {
    Error::InvalidResponse("invalid reservation SOAP response")
}

fn document(value: &str) -> Result<Document<'_>, Error> {
    if value.len() > MAX_RESPONSE_BYTES {
        return Err(Error::ResponseTooLarge);
    }
    Document::parse_with_options(
        value,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 16_384,
            ..Default::default()
        },
    )
    .map_err(|_| invalid())
}

fn child<'a, 'input>(parent: Node<'a, 'input>, name: &str) -> Result<Node<'a, 'input>, Error> {
    optional_child(parent, name)?.ok_or_else(invalid)
}
fn optional_child<'a, 'input>(
    parent: Node<'a, 'input>,
    name: &str,
) -> Result<Option<Node<'a, 'input>>, Error> {
    let mut matching = parent
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == name);
    let node = matching.next();
    if matching.next().is_some() {
        return Err(invalid());
    }
    Ok(node)
}
fn value(parent: Node<'_, '_>, name: &str) -> Result<String, Error> {
    let node = child(parent, name)?;
    if node.children().any(|n| n.is_element()) {
        return Err(invalid());
    }
    Ok(node.children().filter_map(|n| n.text()).collect())
}
fn number(parent: Node<'_, '_>, name: &str) -> Result<u32, Error> {
    value(parent, name)?.trim().parse().map_err(|_| invalid())
}
fn hex(value: &str) -> Result<u32, Error> {
    let value = value.trim();
    if let Some(value) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u32::from_str_radix(value, 16).map_err(|_| invalid())
    } else {
        value.parse().map_err(|_| invalid())
    }
}
fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn elements(candidate: &ReservationCandidate, recurrence: Recurrence) -> Result<String, Error> {
    candidate.validate()?;
    // The device assigns the one-off rule itself when the field is empty.
    let condition = match recurrence {
        Recurrence::Once => String::new(),
        _ => recurrence.condition_id(candidate.start_time),
    };
    let date = DateTime::from_timestamp(candidate.start_time, 0)
        .ok_or(Error::InvalidConfiguration("invalid reservation time"))?
        .with_timezone(&FixedOffset::east_opt(9 * 3600).unwrap())
        .to_rfc3339_opts(SecondsFormat::Secs, false);
    Ok(format!(
        "<xsrs xmlns=\"{XSRS}\"><item id=\"\"><scheduledStartDateTime>{date}</scheduledStartDateTime><scheduledDuration>{}</scheduledDuration><scheduledConditionID>{condition}</scheduledConditionID><scheduledChannelID broadcastingType=\"{}\" channelType=\"2\">0x{:04x}</scheduledChannelID><desiredQualityMode>100</desiredQualityMode><desiredMatchingID type=\"SI_PROGRAMID\">,,0x{:04x},0x{:04x}</desiredMatchingID><reservationCreatorID>2000</reservationCreatorID><priorityFlag>0</priorityFlag><recordDestinationID>HDD</recordDestinationID></item></xsrs>",
        candidate.duration_seconds,
        candidate.broadcasting_type,
        candidate.service_id,
        candidate.network_id,
        candidate.event_id
    ))
}

fn parse_item(item: Node<'_, '_>) -> Result<Reservation, Error> {
    let id = item.attribute("id").ok_or_else(invalid)?.to_owned();
    if !valid_reservation_id(&id) {
        return Err(invalid());
    }
    let date = value(item, "scheduledStartDateTime")?;
    let start = DateTime::parse_from_rfc3339(&date)
        .or_else(|_| DateTime::parse_from_str(&date, "%Y-%m-%dT%H:%M:%S%z"))
        .map_err(|_| invalid())?
        .timestamp();
    let channel = child(item, "scheduledChannelID")?;
    let service =
        u16::try_from(hex(channel.text().ok_or_else(invalid)?)?).map_err(|_| invalid())?;
    let band: u32 = channel
        .attribute("broadcastingType")
        .ok_or_else(invalid)?
        .parse()
        .map_err(|_| invalid())?;
    crate::catalog::check_broadcast(band).map_err(|_| invalid())?;
    let duration = number(item, "scheduledDuration")?;
    if !(0..=253402214399).contains(&start) || duration > 86400 {
        return Err(invalid());
    }
    let program = match optional_child(item, "desiredMatchingID")? {
        Some(matching) if matching.attribute("type") == Some("SI_PROGRAMID") => {
            let identity = value(item, "desiredMatchingID")?;
            let pieces: Vec<_> = identity.split(',').map(hex).collect::<Result<_, _>>()?;
            if pieces.len() != 4 || u32::from(service) != pieces[2] {
                return Err(invalid());
            }
            Some(ReservationCandidate {
                broadcasting_type: band,
                network_id: u16::try_from(pieces[0]).map_err(|_| invalid())?,
                transport_stream_id: u16::try_from(pieces[1]).map_err(|_| invalid())?,
                service_id: service,
                event_id: pieces[3],
                start_time: start,
                duration_seconds: duration,
            })
        }
        _ => None,
    };
    let recording = match child(item, "recordingFlag").ok().and_then(|n| n.text()) {
        Some("0") => Some(false),
        Some("1") => Some(true),
        None => None,
        _ => return Err(invalid()),
    };
    Ok(Reservation {
        id,
        broadcasting_type: band,
        service_id: service,
        start_time: start,
        duration_seconds: duration,
        program,
        condition_id: value(item, "scheduledConditionID")?,
        recording,
        quality: number(item, "desiredQualityMode")?,
        destination: value(item, "recordDestinationID")?,
    })
}

fn parse_items(text: &str) -> Result<Vec<Reservation>, Error> {
    let doc = document(text)?;
    let root = doc.root_element();
    if !root.has_tag_name((XSRS, "xsrs")) {
        return Err(invalid());
    }
    let mut ids = HashSet::new();
    let mut items = Vec::new();
    for node in root.children().filter(|n| n.is_element()) {
        if !node.has_tag_name((XSRS, "item")) || items.len() >= 256 {
            return Err(invalid());
        }
        let item = parse_item(node)?;
        if !ids.insert(item.id.clone()) {
            return Err(invalid());
        }
        items.push(item);
    }
    Ok(items)
}

impl NasneClient {
    async fn reservation_soap(
        &self,
        action: &str,
        arguments: &[(&str, String)],
    ) -> Result<HashMap<String, String>, Error> {
        let args: String = arguments
            .iter()
            .map(|(name, value)| format!("<{name}>{}</{name}>", escape(value)))
            .collect();
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><s:Envelope xmlns:s=\"{SOAP}\"><s:Body><u:{action} xmlns:u=\"{SERVICE}\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">{args}</u:{action}></s:Body></s:Envelope>"
        );
        let url = self
            .schedule_origin
            .join("/XSRS")
            .map_err(|_| Error::Transport)?;
        let (status, raw) = self
            .response(
                self.http
                    .post(url)
                    .header("Content-Type", "text/xml; charset=\"utf-8\"")
                    .header("SOAPAction", format!("\"{SERVICE}#{action}\""))
                    .body(body),
                MAX_RESPONSE_BYTES,
                true,
            )
            .await?;
        let text = std::str::from_utf8(&raw).map_err(|_| invalid())?;
        let doc = document(text)?;
        let root = doc.root_element();
        if !root.has_tag_name((SOAP, "Envelope")) {
            return Err(invalid());
        }
        let body = child(root, "Body")?;
        if body.children().filter(|n| n.is_element()).count() != 1
            || !body.has_tag_name((SOAP, "Body"))
        {
            return Err(invalid());
        }
        if let Ok(fault) = child(body, "Fault") {
            let code = fault
                .descendants()
                .find(|n| n.has_tag_name("errorCode"))
                .and_then(|n| n.text())
                .and_then(|s| s.parse::<i64>().ok())
                .ok_or_else(invalid)?;
            return Err(Error::Device(code));
        }
        if status != 200 {
            return Err(Error::HttpStatus(status));
        }
        let response = child(body, &format!("{action}Response"))?;
        if !response.has_tag_name((SERVICE, format!("{action}Response").as_str())) {
            return Err(invalid());
        }
        if response.children().filter(|n| n.is_element()).count() > 16 {
            return Err(invalid());
        }
        let mut values = HashMap::new();
        for node in response.children().filter(|n| n.is_element()) {
            let name = node.tag_name().name();
            if values
                .insert(name.to_owned(), value(response, name)?)
                .is_some()
            {
                return Err(invalid());
            }
        }
        Ok(values)
    }

    /// A bounded, consistent snapshot for mutation preflight and read-back.
    pub async fn reservation_snapshot(&self) -> Result<Vec<Reservation>, Error> {
        let mut result = Vec::new();
        let mut version = None;
        let mut expected_total = None;
        let mut seen = HashSet::new();
        loop {
            let reply = self
                .reservation_soap(
                    "X_GetRecordScheduleList",
                    &[
                        ("SearchCriteria", String::new()),
                        ("Filter", "*".into()),
                        ("StartingIndex", result.len().to_string()),
                        ("RequestedCount", "50".into()),
                        ("SortCriteria", String::new()),
                    ],
                )
                .await?;
            let num = |name| {
                reply
                    .get(name)
                    .ok_or_else(invalid)?
                    .parse::<usize>()
                    .map_err(|_| invalid())
            };
            let count = num("NumberReturned")?;
            let total = num("TotalMatches")?;
            let update = num("UpdateID")?;
            if version.is_some_and(|v| v != update) || expected_total.is_some_and(|v| v != total) {
                return Err(invalid());
            }
            version = Some(update);
            expected_total = Some(total);
            let page = parse_items(reply.get("Result").ok_or_else(invalid)?)?;
            if total > 256
                || count > 50
                || count != page.len()
                || result.len() + count > total
                || (count == 0 && result.len() < total)
            {
                return Err(invalid());
            }
            for item in page {
                if !seen.insert(item.id.clone()) {
                    return Err(invalid());
                }
                result.push(item);
            }
            if result.len() == total {
                return Ok(result);
            }
        }
    }

    pub async fn reservation_has_conflicts(
        &self,
        candidate: &ReservationCandidate,
        recurrence: Recurrence,
    ) -> Result<bool, Error> {
        let reply = self
            .reservation_soap(
                "X_GetConflictList",
                &[("Elements", elements(candidate, recurrence)?)],
            )
            .await?;
        let doc = document(reply.get("Result").ok_or_else(invalid)?)?;
        if !doc.root_element().has_tag_name((XSRS, "xsrs")) {
            return Err(invalid());
        }
        let mut found = false;
        for node in doc.root_element().children().filter(|n| n.is_element()) {
            if !node.has_tag_name((XSRS, "item")) {
                return Err(invalid());
            }
            found = true;
        }
        Ok(found)
    }

    /// Sends exactly one create. An error after dispatch may have an unknown outcome.
    pub async fn create_reservation(
        &self,
        candidate: &ReservationCandidate,
        recurrence: Recurrence,
    ) -> Result<String, Error> {
        let reply = self
            .reservation_soap(
                "X_CreateRecordSchedule",
                &[("Elements", elements(candidate, recurrence)?)],
            )
            .await?;
        let raw = reply.get("RecordScheduleID").ok_or_else(invalid)?.trim();
        // This device response prefixes the decimal list ID with literal "0x".
        let id = raw
            .strip_prefix("0x")
            .or_else(|| raw.strip_prefix("0X"))
            .unwrap_or(raw);
        if !valid_reservation_id(id) {
            return Err(invalid());
        }
        Ok(id.to_owned())
    }

    /// Cancels only the explicitly supplied reservation; never retries. For a
    /// recurring reservation this removes the whole series.
    pub async fn cancel_reservation(&self, id: &str) -> Result<(), Error> {
        if !valid_reservation_id(id) {
            return Err(Error::InvalidConfiguration("invalid reservation ID"));
        }
        self.reservation_soap(
            "X_DeleteRecordSchedule",
            &[("RecordScheduleID", id.to_owned())],
        )
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row() -> String {
        format!(
            "<xsrs xmlns=\"{XSRS}\"><item id=\"18446744073709551615\"><scheduledStartDateTime>2100-01-01T09:00:00+0900</scheduledStartDateTime><scheduledDuration>1800</scheduledDuration><scheduledConditionID>1</scheduledConditionID><scheduledChannelID broadcastingType=\"2\" channelType=\"2\">0x0065</scheduledChannelID><desiredMatchingID type=\"SI_PROGRAMID\">0x0066,0x000c,0x0065,0x0123</desiredMatchingID><recordingFlag>0</recordingFlag><desiredQualityMode>100</desiredQualityMode><recordDestinationID>HDD</recordDestinationID></item></xsrs>"
        )
    }
    #[test]
    fn parses_exact_ids_dates_and_program_identity() {
        let rows = parse_items(&row()).unwrap();
        assert_eq!(rows[0].id, "18446744073709551615");
        let program = rows[0].program.as_ref().unwrap();
        assert_eq!(program.start_time, 4102444800);
        assert_eq!(program.event_id, 0x123);
        assert_eq!(rows[0].recording, Some(false));
        let payload = elements(program, Recurrence::Once).unwrap();
        assert!(payload.contains(">2100-01-01T09:00:00+09:00<"));
        assert!(payload.contains(">,,0x0066,0x0123<"));
        assert!(payload.contains("<priorityFlag>0</priorityFlag>"));
        assert!(!payload.contains("<title>"));
        assert!(payload.contains("<scheduledConditionID></scheduledConditionID>"));
        // 2100-01-01 is a Friday.
        let weekly = elements(program, Recurrence::Weekly).unwrap();
        assert!(weekly.contains("<scheduledConditionID>w5</scheduledConditionID>"));
    }
    #[test]
    fn weekly_rules_use_the_jst_weekday() {
        let time = |text| DateTime::parse_from_rfc3339(text).unwrap().timestamp();
        for (start, rule) in [
            ("2026-12-21T00:00:00+09:00", "w1"),
            ("2026-12-20T15:00:00Z", "w1"),
            ("2026-12-20T23:59:59+09:00", "w7"),
            ("2026-12-26T12:00:00+09:00", "w6"),
            ("1970-01-01T09:00:00+09:00", "w4"),
        ] {
            assert_eq!(
                Recurrence::Weekly.condition_id(time(start)),
                rule,
                "{start}"
            );
        }
        for rule in ["1", "d", "w15", "w16", "w1", "w7"] {
            assert!(Recurrence::from_condition_id(rule).is_some(), "{rule}");
        }
        for rule in ["", "0", "w", "w0", "w8", "w17", "W1", "w1 "] {
            assert_eq!(Recurrence::from_condition_id(rule), None, "{rule}");
        }
    }
    #[test]
    fn preserves_reservations_without_a_supported_program_identity() {
        let matching = "<desiredMatchingID type=\"SI_PROGRAMID\">0x0066,0x000c,0x0065,0x0123</desiredMatchingID>";
        let missing = row()
            .replace(matching, "")
            .replace("<scheduledConditionID>1", "<scheduledConditionID>w1");
        let rows = parse_items(&missing).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "18446744073709551615");
        assert_eq!(rows[0].condition_id, "w1");
        assert_eq!(rows[0].program, None);
        assert_eq!((rows[0].broadcasting_type, rows[0].service_id), (2, 0x65));
        assert_eq!(
            (rows[0].start_time, rows[0].duration_seconds),
            (4102444800, 1800)
        );
        let unsupported = row().replace("SI_PROGRAMID", "SI_SERIESID");
        assert_eq!(parse_items(&unsupported).unwrap()[0].program, None);
        let duplicate = row().replace(matching, &format!("{matching}{matching}"));
        assert!(parse_items(&duplicate).is_err());
    }
    #[test]
    fn malformed_xml_counts_and_identity_are_not_guessed() {
        for text in [
            row().replace("0x0065,0x0123", "0x0067,0x0123"),
            row().replace("<scheduledDuration>1800", "<scheduledDuration>-1"),
            row().replace("+0900", "+9999"),
            row().replace("18446744073709551615", "18446744073709551616"),
            row().replace("<recordingFlag>0", "<recordingFlag>2"),
            row().replace(
                "</scheduledDuration>",
                "</scheduledDuration><scheduledDuration>1</scheduledDuration>",
            ),
        ] {
            assert!(parse_items(&text).is_err());
        }
        assert!(
            document(
                "<!DOCTYPE xsrs [<!ENTITY secret SYSTEM 'file:///private'>]><xsrs>&secret;</xsrs>"
            )
            .is_err()
        );
        assert!(document(&format!("<r>{}</r>", "<x/>".repeat(16_384))).is_err());
        assert!(!valid_reservation_id("1</RecordScheduleID>"));
        assert!(!valid_reservation_id("0x123"));
        assert_eq!(escape("<&\"'"), "&lt;&amp;&quot;&apos;");
    }
}
