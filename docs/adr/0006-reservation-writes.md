# ADR 0006: Opt-in one-off reservation writes

Status: implemented and synthetic-tested; hardware writes unverified. Extended with weekly reservations by [ADR 0011](0011-weekly-reservations.md).

## Decision

Add ReservationService `CreateReservation` and `CancelReservation` and corresponding Web confirmation dialogs. Keep writes disabled unless a distinct `NASNE_API_WRITE_TOKEN` is supplied. The API read credential never authorizes writes; the write credential also authorizes reads. Web forwards only the two known mutation paths, requires the exact Origin, and injects its server-held write credential. Built assets contain neither credential. Device listing exposes whether the API has write access configured.

Use the publicly evidenced nasne ScheduledRecording SOAP flow on port 64230 at `/XSRS`; reuse SDK origin validation, pooled HTTP, deadlines, body limits, no redirects, and no retries. `NASNE_SCHEDULE_ORIGIN` supports proxies and synthetic tests. The only new dependency is `roxmltree`, a small XML parser with DTD/external entity resolution disabled and an explicit node limit. The existing SDK has no XML parser; a handwritten parser would be inappropriate for device input. See [protocol evidence](../protocol/reservation-writes.md).

## Supported behavior

- Create only a future program that still matches the current channel/guide identity, start, and duration. Use one-time recording, DR quality, internal HDD, and priority zero. Do not create manual event IDs, change parental settings, remove old reservations, or override device conflicts.
- Check a consistent, bounded reservation snapshot for duplicates and ask the device for conflicts before creating. Serialize writes within this API process. Other device clients can still race with preflight; device rejection and read-back remain authoritative.
- Cancel only the selected, unchanged future one-off reservation whose current recording flag is false. Reject recurring/unknown conditions, active or past entries, missing state, and stale selected fields.
- Read back after dispatch. Confirm creation only when a unique new entry matches the requested program and one-off/DR/HDD settings, and the returned ID when available. Confirm cancellation only when the selected entry is absent. A lost response can be reconciled by the read-back; never send another create/delete automatically.
- Require a random 32–64-character operation ID. Cache the result for that ID and payload, including failures and unknown outcomes. Changed payloads under the same ID fail. Keep at most 4,096 entries per API process and fail closed when full; never evict and resend. Receipts are not durable across process restarts.
- Run each accepted operation in a bounded task that survives caller disconnection/deadline so it can finish read-back. Work is limited to 25 seconds; clients may request RPC deadlines up to 30 seconds. Read clients default to thirty seconds; each SDK exchange retains its five-second deadline except the binary EPG read, which allows twenty seconds. Log only action and confirmed/rejected/unknown outcome.

Web uses explicit confirmation, disables resubmission once sent, and presents sanitized errors or an unknown-result message. The user must inspect reservations before a new attempt after uncertainty. Enabling the write token changes no device state by itself; opening views and refreshing remain read-only.

## Verification and limits

Synthetic SDK/API tests cover XML/DTD bounds, ID precision, dates, malformed snapshots, authorization, input rejection, stale/recurring/recording safeguards, single-dispatch receipts, unknown outcomes, and read-back after the caller deadline. Eighteen Chromium cases cover create/cancel, conflicts, failed read-back, lost create responses, existing reservations without matching identities, and preflight parse-error messages across development, preview, and Bun servers. Existing read-only browser tests and Web proxy tests pass.

No real-device write has been performed, and model/firmware compatibility remains unverified. Container rebuild/start was attempted for this increment but Docker Desktop was unavailable. Existing external authentication/TLS limitations still apply. Recurring creation/update, destination/quality selection, active recording cancellation, recording deletion, and persistent operation history remain out of scope.

A read-only device diagnostic confirmed that some listed reservations omit desiredMatchingID. The SDK now preserves unknown identities, and cancellation/read-back still require a known matching program. Preflight data-loss errors are identified separately from unknown mutation outcomes; sanitized API logs identify the failing read stage. No create or cancel was sent during this diagnostic.
