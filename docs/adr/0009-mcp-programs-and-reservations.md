# ADR 0009: MCP program and opt-in reservation tools

Status: accepted, 2026-12-25. Verified with synthetic mocks only. No real device was contacted.

## Context

[ADR 0007](0007-read-only-mcp.md) exposed device status and storage. The API has since gained program reads ([ADR 0005](0005-program-browsing.md)) and opt-in reservation writes ([ADR 0006](0006-reservation-writes.md)), which AI clients could not use.

## Decision

Cover every device RPC with one thin tool each. `list_channels`, `list_recordings`, `list_reservations`, and `get_program_guide` use the read credential and the read-only annotations of ADR 0007. `create_reservation` and `cancel_reservation` use a separate credential.

- **Writes are opt-in per MCP server.** The reservation tools are registered only when `NASNE_API_WRITE_TOKEN` is set. Without it they are neither listed nor callable, and the server holds no write credential. The value must differ from the read token, reads never use it, and the API still enforces it. Compose fills it from `NASNE_MCP_WRITE_TOKEN`, so an installation that enabled writes for Web does not silently grant them to AI clients.
- **Annotations** mark creation as non-read-only and non-destructive, and cancellation as destructive. Neither is idempotent. Annotations and descriptions ask for user intent but enforce nothing; confirmation prompts belong to the MCP client.
- **Explicit selection.** Every program field is required and is copied from a guide or reservation result. The API compares it with current device state, so a stale or invented selection is rejected. The adapter does not look fields up on the caller's behalf.
- **Operation IDs** are random UUIDs generated per tool call and are not a tool argument. Models do not produce reliable random values, and a reused ID would replay an old receipt. The adapter never resends. A repeated call is a new operation, which the API's duplicate and existence checks reject when the first one took effect.
- **Unknown outcomes.** Only codes the API returns before dispatch or for a definite device rejection are reported as "no change was made". `aborted`, `unavailable`, deadlines, and every other failure are reported as an unknown outcome that must be checked with `list_reservations`. `unavailable` can also mean a failed preflight, so this is deliberately conservative.
- **Times** are RFC 3339 in arguments (offset required) and results (JST), because models convert Unix seconds unreliably. Other values keep the ADR 0007 rules.
- **Guide size.** The API's 24-hour and 256-program limits apply. An optional `service_id` filters the returned programs in the adapter, after that limit, and `truncated` is passed through unchanged.
- **Deadline.** Each RPC now allows thirty seconds, matching the API, because guide reads and confirmed writes can exceed the previous ten.

`chrono` and `uuid` become direct dependencies; both were already in the lockfile.

Program search across the guide stays an API task (`SearchPrograms` in the [roadmap](../roadmap.md)). Streamable HTTP was added later by [ADR 0010](0010-mcp-streamable-http.md). Weekly reservations were added by [ADR 0011](0011-weekly-reservations.md). Recording playback and deletion remain out of scope.

## Verification

Tests run a synthetic device, the real API, and an `rmcp` client: discovery with and without the write credential, pagination, null values, time conversion, guide filtering, invalid input without device access, a confirmed cancellation sent exactly once, stale and past selections, an unconfirmed cancellation, and API rejection of the credential. A recording RPC server checks creation fields, credentials, and fresh operation IDs. The built API and MCP binaries also completed guide, create, duplicate create, list, and cancel against `tests/rpc/mock-nasne.mjs`; that run is manual and not part of CI.

The container images were not rebuilt for this change. Real-device behavior and specific AI clients remain unverified.
