# ADR 0013: Weekly reservations in Web

Status: accepted, 2026-12-26. Verified with synthetic mocks only. No real device was contacted.

## Context

[ADR 0011](0011-weekly-reservations.md) added weekly series to the API and MCP and left Web with one-off reservations only. Web could neither show that a reservation repeats nor create or cancel a series.

## Decision

Web uses the existing API contract; the API remains the authority for every check.

- **Creation.** A guide program can be reserved one time (default) or weekly. The confirmation states the weekday and time in JST. A program shortly after midnight belongs to the new calendar day, as in the API.
- **Listing.** Web always sends `include_recurrence` and shows the rule in lists and details. A rule that was not read or not recognized is shown as unknown, never as one time.
- **Cancellation.** Web sends the recurrence the device listed. The weekly confirmation says that the whole series is removed, not just one broadcast. A series without a target program can be cancelled, including after its listed slot ended; one that is on air is not offered.
- **Display only.** Daily, Monday-Friday, Monday-Saturday, and unknown rules cannot be cancelled, and the details say so. This includes one-off entries whose rule could not be read: guessing "one time" would hide a possible series, and the API needs the same device read before cancelling anyway.
- **Version skew.** If the create response does not confirm a weekly request as weekly, Web reports that a reservation exists but may record only once, and does not resend. An older API also lists no rules, so Web shows them as unknown and offers no cancellation until the API is updated.

Explicit confirmation, single dispatch, unknown-outcome messages, write-token handling, and Origin checks are unchanged from [ADR 0006](0006-reservation-writes.md).

## Consequences

Each reservation page now causes an additional SOAP snapshot read on the device. It is best effort: if it fails, the list is still shown with unknown rules, possibly after the device timeout. Overview reads up to 16 pages per device, so it stops requesting rules for later pages when the first page returned none.

## Verification and limits

Chromium tests cover weekly creation, listing, and cancellation on the development, preview, and Bun servers; duplicates of a program and of a weekly slot; every rule; a failed rule read; series without a target; a series on air; a changed rule; an API that ignores the recurrence; and Japanese text.

Device behavior remains unverified, as listed in ADR 0011. Editing a rule, skipping one week, and quality or destination selection are not offered.
