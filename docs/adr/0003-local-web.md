# ADR 0003: Local read-only Web dashboard

Status: accepted for local mock verification, 2026-12-17.

## Context

The API already exposes device and storage reads. Local verification needs a usable browser view while authentication and connection settings must come exclusively from environment variables. A browser bundle cannot keep an embedded shared token secret.

## Decision

Reuse TypeScript, native DOM, Vite, and the generated Connect client. No UI framework or runtime dependency is needed for this dashboard. Node type definitions are added for the server-side configuration and tests.

For everyday development, run the API with the existing Docker Compose service and Vite on the host. `bun run --no-env-file dev:local` starts/builds the API service, then starts Vite in the foreground. Export configuration once in that shell so both processes use the same token. The Web proxy targets the API's published host port, not the Compose service name. Source changes use Vite's live updates without rebuilding an image. Ctrl-C stops Vite; `docker compose stop nasne-api` stops the API separately. Native API startup remains available for synthetic browser tests and SDK/API development.

The small shell helper forwards API variables through `WSLENV` for the Windows Docker CLI, preserving existing entries; this variable has no effect on native Linux Docker. A failed Compose command stops the workflow before Vite starts. Synthetic command stubs verify launch order, shared environment, WSL forwarding, and failure handling without starting containers or accessing hardware.

The Web process requires `NASNE_API_ORIGIN` and `NASNE_API_TOKEN`. The existing API process continues to require `NASNE_DEVICE_ID`, `NASNE_ORIGIN`, and the same `NASNE_API_TOKEN`. Validate Web settings before listening, and omit values from validation errors. Vite environment-file loading is disabled with `envDir: false`; documented Bun commands use `--no-env-file` to disable Bun's separate automatic loading. There are no connection files, runtime configuration endpoints, or browser connection/token inputs. Builds require no settings and contain neither secret nor API/device origins. Restart servers to change settings.

Both Vite development and built preview bind to `127.0.0.1`. The browser uses same-origin Connect without credentials; the proxy supplies the token for the four existing read methods. An explicit authorization header is preserved so other clients and authorization regression tests retain their behavior. Echo remains a public transport probe. The proxy rejects unknown methods, non-POST requests, unexpected Host/Origin headers, and cross-origin Fetch Metadata, before adding credentials or contacting the API. It does not follow redirects, sets a twelve-second upstream timeout, and marks RPC responses `no-store`. This is local access for the machine's user, not a login system or remote publication design.

On load and manual refresh, discover the single configured device via `ListDevices`, read its status, list HDDs, then read each reported HDD sequentially, including ID zero. Sequential reads respect the API admission budget and SDK serialization. There is no background polling or automatic retry. Refresh is disabled during collection; previous results and the success timestamp are removed before new reads. A section or HDD failure leaves other successful reads visible and suppresses the overall success timestamp.

Render names and values as text. Show missing values as `Unknown`, preserve zero, and format capacities directly from `bigint` without conversion to floating point. Keep raw status codes and flags without guessing meanings; identify byte units as provisional. Show sanitized error categories and authentication guidance without reflecting upstream messages. Use semantic sections, definition lists, live status/error announcements, keyboard focus, and a layout that fits narrow screens.

## Verification and limits

Chromium tests exercise the dashboard through both development and built-preview servers against the synthetic device/API. They cover exact uint64 capacity, missing versus zero values, raw state codes, manual refresh, cleared stale results, partial failures and recovery, authentication errors, empty lists, text rendering, loading controls, and narrow layouts. Proxy checks cover cross-origin/Host/method rejection and successful server-side credential injection; configuration checks cover required values, invalid origins/tokens, and credential-free built assets. Existing generated-client and Echo transport checks remain.

Tests never use real device settings. Hardware compatibility, raw state meanings, and capacity units remain unverified. MCP, Exporter, multiple-device UI, and production/static-only hosting are outside this increment. Standalone Bun serving and a separate Web image were added later in [ADR 0004](0004-standalone-web-server.md). The host Vite server with the API's Compose service remains the development workflow. Serving `dist/` alone cannot authenticate RPCs; use the local preview proxy for built verification.

References: [API contract](0002-read-only-api.md), [Vite environment-file controls](https://vite.dev/config/shared-options#envdir), [Vite preview proxy](https://vite.dev/config/preview-options#preview-proxy), [Bun environment-file controls](https://bun.com/docs/runtime/environment-variables).
