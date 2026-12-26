# Provisional reservation write contract

Reviewed on 2026-12-19. **Writes remain synthetic-verified only. A read-only hardware diagnostic confirmed snapshot parsing, including entries without desiredMatchingID.** These protocol facts do not establish compatibility with any particular firmware. No third-party source or captured device data was copied into the implementation or fixtures.

## Evidence and selected transport

TorneMobileHomeBrew documents its measured ScheduledRecording flow at commit `ff98666a943d05b4fe4354174f300fdfc1c8ae4c`:

- [Endpoint table](https://github.com/mar1mo-41414/TorneMobileHomeBrew/blob/ff98666a943d05b4fe4354174f300fdfc1c8ae4c/lib/core/endpoints.dart): port 64230, `/XSRS`, service `urn:schemas-xsrs-org:service:X_ScheduledRecording:2`.
- [Service operations](https://github.com/mar1mo-41414/TorneMobileHomeBrew/blob/ff98666a943d05b4fe4354174f300fdfc1c8ae4c/lib/core/services/schedule_service.dart): list, conflict, create/delete actions and create-response ID normalization. Its automatic cleanup/retry behavior is not adopted.
- [Models](https://github.com/mar1mo-41414/TorneMobileHomeBrew/blob/ff98666a943d05b4fe4354174f300fdfc1c8ae4c/lib/core/models/schedule.dart): one-off condition, default recording parameters, canonical decimal list IDs, and recurring/unknown conditions.
- [XSRS representation](https://github.com/mar1mo-41414/TorneMobileHomeBrew/blob/ff98666a943d05b4fe4354174f300fdfc1c8ae4c/lib/core/parsing/xsrs.dart) and [SOAP transport](https://github.com/mar1mo-41414/TorneMobileHomeBrew/blob/ff98666a943d05b4fe4354174f300fdfc1c8ae4c/lib/core/transport/soap_transport.dart): envelope/action framing, XML text arguments, create template, and list fields.

The [JSON write investigation](https://note.com/chiyoz/n/na0786dc3ecbc) also identifies media-port create/conflict endpoints, but does not supply a complete cancellation contract. Use one evidenced SOAP path for both writes and their preflight/read-back rather than guessing missing JSON fields or adding transport fallbacks.

## Request and response shapes

All four SOAP actions use HTTP POST, `Content-Type: text/xml; charset="utf-8"`, a quoted `SOAPAction` with the service URN plus `#Action`, and SOAP 1.1 Envelope/Body namespaces. The API supplies the configured origin; callers cannot supply a URL. No device token or media/DRM operation is involved in this flow.

| Action | Arguments / result |
| --- | --- |
| `X_GetRecordScheduleList` | Empty SearchCriteria/SortCriteria, Filter `*`, StartingIndex and RequestedCount 50. Parse escaped XSRS Result plus NumberReturned, TotalMatches and UpdateID |
| `X_GetConflictList` | Escaped XSRS Elements for the candidate. An empty XSRS Result means no conflict; any item blocks creation |
| `X_CreateRecordSchedule` | Escaped XSRS Elements. RecordScheduleID is a decimal identifier, sometimes prefixed with literal `0x`; remove that prefix without hexadecimal conversion, then verify against the list |
| `X_DeleteRecordSchedule` | Canonical decimal RecordScheduleID. Empty successful action response is acknowledged, but absence in the next list confirms completion |

Create Elements contains an XSRS item with empty `id`, scheduledStartDateTime as RFC 3339 with `+09:00`, scheduledDuration in seconds, scheduledConditionID (empty for a one-off, or a recurrence rule), scheduledChannelID as hexadecimal service ID with broadcastingType and channelType 2, desiredQualityMode 100, desiredMatchingID type SI_PROGRAMID in `,,0xNETWORK,0xEVENT` form, reservationCreatorID 2000, priorityFlag 0, and recordDestinationID HDD. There is no title field. The application revalidates the selected EPG identity and preserves its event ID.

List entries use the full network/transport/service/event matching tuple, a decimal string item ID, condition ID (`1` for a supported one-off), duration, quality, destination, and recording flag. Compact timezone offsets on listed dates are accepted. Recurrence placeholders can carry event ID 65536, which cannot be submitted as a new EPG reservation. Some existing reservations omit desiredMatchingID or use an unsupported matching type. Preserve these entries with unknown program identity so they do not invalidate the whole snapshot; they cannot confirm a new program, and only a weekly series can be cancelled without an identity. Malformed supported identities still fail validation. Unsupported/missing state is never inferred to be safe to cancel.

### Recurrence rules

Reviewed on 2026-12-25 at TorneMobileHomeBrew commit `e3f21b7c72d4447dfad22958d446d9371a195f70`, whose author measured the values from reservations made by the official app: [rule mapping](https://github.com/mar1mo-41414/TorneMobileHomeBrew/blob/e3f21b7c72d4447dfad22958d446d9371a195f70/lib/app/recurring_schedule.dart) and [condition classes](https://github.com/mar1mo-41414/TorneMobileHomeBrew/blob/e3f21b7c72d4447dfad22958d446d9371a195f70/lib/core/models/schedule.dart). They are not verified on our hardware.

| `scheduledConditionID` | Meaning |
| --- | --- |
| `1` (sent as empty) | One-off |
| `d` | Daily |
| `w1` to `w7` | Weekly, Monday to Sunday by the program's JST start |
| `w15` / `w16` | Monday-Friday / Monday-Saturday |

A series is one list entry. After each broadcast the device moves its start and matching identity to the next occurrence. If the device finds no target program, the entry carries event ID 65536 and can stay listed after its end. `X_DeleteRecordSchedule` with the entry's ID cancels the series. Any other value is unknown and is never treated as a one-off.

## Bounds and error behavior

Each HTTP body is limited to 1 MiB, XML to 16,384 nodes and at most 16 SOAP output arguments, snapshots to 256 entries in 50-item pages. Duplicate IDs, inconsistent counts, changing UpdateID/totals, malformed XML, unknown response envelopes, and mismatched service identity fail. DTD/entity resolution is disabled. IDs are validated as decimal strings within uint64 range and never converted to JavaScript numbers. All arguments are XML-escaped, including nested Elements.

HTTP 500 SOAP faults yield only the numeric device code internally; external errors omit raw descriptions, responses, addresses, and IDs. A fault rejects the operation without retry. Transport/malformed-response failures after dispatch trigger read-back, and unverifiable results are reported as unknown. No automatic cleanup, reservation substitution, event-ID rewriting, forced-priority create, or mutation retry is implemented. API token checks, serialized operations, and bounded process-local receipts are described in [ADR 0006](../adr/0006-reservation-writes.md).

## Remaining device confirmation

Confirm service path/model/firmware, broadcasting/channel attributes, one-off/DR/HDD settings, ID correspondence with JSON reservation lists, faults/conflicts, and delayed visibility after writes. A real-device trial must name an authorized future program and explicitly authorize both its creation and cancellation. Keep captures private; regular tests and CI use independently generated synthetic XML and mutable mock state only.
