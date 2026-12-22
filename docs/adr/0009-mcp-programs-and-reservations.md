# ADR 0009: MCP program browsing and opt-in reservation writes

Status: accepted. Synthetic verification only; no real device was contacted.

## Context

The API already exposes channels, paged recordings/reservations, a bounded program guide, and separately authorized reservation creation/cancellation. The original [MCP adapter](0007-read-only-mcp.md) exposes only device listing, status, and storage. AI clients need the six existing API operations without duplicating device protocols or reservation policy.

## Decision

Keep stdio and generated gRPC clients. Add `list_channels`, `list_recordings`, `list_reservations`, and `get_program_guide` with the existing read credential. Each page call fetches one page, preserving `total_count` and nullable `next_offset`. Guide calls preserve the API's half-open window of at most 24 hours and `truncated` flag. Omitted read `device_id` resolves only for a single configured device.

Add `create_reservation` and `cancel_reservation` only when a non-empty `NASNE_API_WRITE_TOKEN` is configured. Validate its bearer-token syntax and reject reuse of the read token without echoing either secret. Compose forwards the optional token. The API must independently have the same write credential configured. Read calls keep using `NASNE_API_TOKEN`; only ReservationService calls use the write credential, with exactly one Authorization header. Without the write token, write routes are removed from both discovery and dispatch.

Write schemas require an explicit source device ID and caller-provided random operation ID. Creation requires the full guide program identity. Cancellation requires the reservation ID and all expected program fields from the selected row. The API remains responsible for validation, preflight, conflicts, duplicate checks, serialization, bounded process-local receipts, stale-selection rejection, and read-back confirmation. MCP sends each write once and performs no retry. Writes and guide reads use a 30-second deadline for preflight/read-back and slow EPG responses; other reads retain ten seconds per RPC.

All tools publish structured JSON with matching text and output schemas. Program text is labeled untrusted data in schemas and instructions. Missing fields remain `null`, and 64-bit fields and timestamp arguments are decimal strings. Results include the source device ID. No extra dependency or device connection is added.

Read tools advertise read-only, non-destructive, idempotent annotations. Creation advertises a non-destructive write; cancellation advertises a destructive write. Both writes conservatively advertise `idempotentHint: false`, because API receipts last only for the API process lifetime. Server instructions and tool descriptions call for user confirmation. Permissions are enforced by the API, not annotations or instructions.

Write errors retain sanitized RPC codes, including `already_exists` and `aborted`, and direct the caller to inspect `list_reservations` before any new attempt. They never suggest blindly retrying. Preserve the original operation ID and identical payload, and check for API restarts before attempting receipt replay. No tokens, origins, program text, or raw errors are logged.

## Verification

- In-process MCP tests cover seven read tools by default and nine tools when opted in, annotations, strict schemas, required write identity, unknown arguments, page continuation, unknown values, 64-bit precision, and a real API guide read over synthetic binary fixtures delayed beyond ten seconds.
- Synthetic device/API/MCP tests cover separate write authorization, denied/unknown credentials, confirmed cancellation, operation receipt replay, changed payload rejection, unknown write outcomes, and no duplicate delete or secret forwarding to the device.
- A synthetic ReservationService checks creation's exact program identity, operation ID, single write Authorization header, and confirmed result forwarding independently of dated EPG fixtures.
- A separate binary stdio smoke check against the real API and `tests/rpc/mock-nasne.mjs` exercised all six added tools, confirmed creation/cancellation, and replayed both operation IDs with exactly two device writes in total.
- Binary stdio tests cover disabled/enabled write discovery, clean stdout, stderr logs, invalid token configuration, no secret output, and clean shutdown.

Hardware compatibility, real-device writes, specific external MCP clients, remote access, and Streamable HTTP remain unverified or unimplemented.
