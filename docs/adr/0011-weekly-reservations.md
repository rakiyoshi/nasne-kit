# ADR 0011: Weekly reservations through MCP

Status: accepted, 2026-12-25. Verified with synthetic mocks only. No real device was contacted.

## Context

[ADR 0006](0006-reservation-writes.md) and [ADR 0009](0009-mcp-programs-and-reservations.md) cover one-off reservations. AI clients could neither tell that a listed reservation repeats nor create or cancel one. The device stores a series as one entry with a recurrence rule and moves it to the next broadcast itself; see the [protocol evidence](../protocol/reservation-writes.md#recurrence-rules).

## Decision

- **Scope.** Create and cancel weekly series. Daily, Monday-Friday, and Monday-Saturday rules are listed but not changed. Editing a rule and skipping one week are not offered. Web was left unchanged here; [ADR 0013](0013-web-weekly-reservations.md) later added weekly series to it.
- **Listing.** `ListReservations` gains `include_recurrence`, which MCP always sets. The JSON list has no known rule field, so the API also reads the SOAP snapshot and joins it by reservation ID. This is best effort: if the snapshot fails or lacks the ID, the list succeeds and the rule is unknown (`null` in MCP), never `once`. Web did not request it until [ADR 0013](0013-web-weekly-reservations.md).
- **Creation.** The weekday comes from the program's start in JST. All one-off checks apply. A series for the same channel, weekday, and start time is also a duplicate, because the device lists only its next target. Read-back must show the same rule.
- **Cancellation.** The caller states the recurrence, and it must match the device. An omitted value means one-off, so existing clients still cannot remove a series. Unrecognized rules match nothing. Cancelling removes the whole series, which the tool description states.
- **Series without a target.** When the device finds no matching program, an entry can have event ID 65536 or no program identity, and can stay listed after its slot ended. Such a series can be cancelled: channel, start, duration, and rule must still match, and so must the event ID whenever the device lists one. A series that is recording, or whose slot is on air, is rejected.
- **Version skew.** An older API ignores the new field and would create a one-off reservation. The create response therefore confirms the rule, and MCP reports an error if a weekly request was not confirmed as weekly.

## Verification and limits

Rust tests cover weekday calculation, rule parsing, listing by ID and without a snapshot, series with and without a target, every mismatch above without a write, and version skew. One RPC test creates, lists, rejects a duplicate of, and cancels a series against `tests/rpc/mock-nasne.mjs`.

Rule values, the read-back form of a new series, and cancellation of a whole series by one delete remain unverified on hardware.
