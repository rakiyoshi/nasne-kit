# ADR 0007: Read-only stdio MCP server

Status: accepted, 2026-12-19. Verified with synthetic mocks, in-process MCP clients, the built binary, and separate API/MCP containers. No real device was contacted. [ADR 0009](0009-mcp-programs-and-reservations.md) later added program and opt-in reservation tools and a longer RPC deadline; the transport, packaging, and error rules below still apply. [ADR 0010](0010-mcp-streamable-http.md) adds an opt-in HTTP transport.

## Context

Phase 1 needs AI clients to read device status and HDD capacity. [ADR 0004](0004-standalone-web-server.md) places MCP in its own container, calling the API directly rather than embedding it or routing through Web. The architecture names the official Rust SDK `rmcp` as the candidate and requires stdio logs on stderr, device text treated as data, and no remote Streamable HTTP until authentication, Origin checks, and sessions are verified.

## Decision

Add `apps/mcp` (`nasne-mcp`), a thin adapter built on `rmcp` 3.16.0 (exact pin, default features off; `macros`, `server`, `transport-io`). It uses only the stdio transport. Streamable HTTP is not compiled in.

It exposes exactly three tools; resources and prompts are not advertised:

| Tool | Arguments | RPCs |
| --- | --- | --- |
| `list_devices` | none | `ListDevices` (configuration only; added by [ADR 0008](0008-multiple-devices.md)) |
| `get_device_status` | optional `device_id` | `ListDevices` (only when `device_id` is omitted), then `GetDeviceStatus` |
| `get_storage_info` | optional `device_id`, optional `storage_id` | `ListDevices` (when omitted), `ListStorage`, then `GetStorageInfo` once per selected HDD, sequentially |

- An omitted `device_id` resolves only when the API lists exactly one device; otherwise the tool asks for one. Supplied IDs are checked against the API's 1-64 character rule before any RPC.
- `get_storage_info` reads every listed HDD when `storage_id` is omitted. A `storage_id` absent from the current list is reported, not guessed. MCP performs this fan-out instead of the API because it is one consumer's choice; reads remain sequential so a single tool call never takes more than one of the API's four admission slots.
- Any failed constituent read fails the whole tool call. There are no partial results, caches, background polling, or automatic retries.
- Results are structured content with output schemas and an identical JSON text block. Missing values are `null` (unknown, not zero or idle). Signed and unsigned 64-bit values are decimal strings, as in Protobuf JSON, so JavaScript clients cannot lose precision. Byte units stay provisional.
- All tools are annotated `readOnlyHint: true`, `destructiveHint: false`, `idempotentHint: true`, `openWorldHint: false`. Annotations are hints; enforcement comes from the API, which grants this credential only read methods. The MCP server never receives a write token. Read/write/destructive tool separation stays a Phase 3 task.
- Device-provided names are labeled as untrusted data in schemas and server instructions.

## Configuration, transport, and errors

| Variable | Meaning |
| --- | --- |
| `NASNE_API_ORIGIN` | API origin, default `http://127.0.0.1:8080`. Only `http://host[:port]`; no credentials, path, query, or fragment |
| `NASNE_API_TOKEN` | Required read token, same format as the API's |

Validation contacts nothing and omits values from errors. The adapter uses generated Rust clients over native gRPC (plaintext HTTP/2) with a ten-second deadline per RPC and a bearer header. TLS to the API is out of scope; keep the API on loopback or a private Compose network.

Standard output carries only MCP JSON-RPC. All logs, including `rmcp`'s, go to stderr through `tracing-subscriber` without ANSI colors. Logs record tool outcomes and RPC codes, never tokens, origins, or device names. The process ends cleanly when stdin closes or on Ctrl-C.

RPC failures become tool errors (`isError: true`) with fixed messages and the code name, for example `the device or the API is unavailable (unavailable)`. Raw RPC messages are never forwarded, so transport errors cannot leak API addresses. Malformed or unknown arguments are rejected by `rmcp` deserialization as tool errors before any RPC.

New direct dependencies: `rmcp`, `schemars` (input/output schemas), `tracing` and `tracing-subscriber` (stderr logging), and `http` (origin validation; already in the lockfile through `connectrpc`).

## Packaging

`apps/mcp/Dockerfile` builds only `nasne-mcp` with the pinned Rust image and `Cargo.lock`, and runs it as a non-root user with no exposed ports. The API source is copied because it is a workspace member and a test-only dependency; it is not in the image. Compose defines `nasne-mcp` under the `mcp` profile so `docker compose up` does not start it; MCP clients launch it with `docker compose run --rm -i -T nasne-mcp`. It reaches `http://nasne-api:8080` on the Compose network. CI builds the image.

## Verification

- In-process tests run a synthetic loopback nasne, the real API service, and an `rmcp` client over an in-memory duplex. They cover tool discovery (names, annotations, input/output schemas, no resources or prompts), device resolution, all-disk and single-disk reads, `null` versus zero, uint64 maximum, sanitized device failures (HTTP 500, device error codes), unknown devices, invalid IDs, rejected credentials, a stopped device, a stopped API, recovery, and invalid arguments.
- Binary tests drive the built executable over pipes: every stdout line is a JSON-RPC response, logs appear on stderr, closing stdin exits successfully, and invalid configuration exits without stdout output or secrets.
- Container checks: separate API and MCP images were built and run with host networking against the existing `tests/rpc/mock-nasne.mjs`. Initialization, tool listing, and both tools returned mock values; stopping the mock and then the API produced `unavailable` tool errors. The MCP container runs as UID 65532. The sandbox required its proxy CA in a temporary local copy of the Dockerfiles; the committed Dockerfiles are unchanged by that workaround.

These checks do not establish hardware compatibility, compatibility with specific MCP clients beyond the `rmcp` client and raw JSON-RPC, Streamable HTTP, or remote use.

References: [MCP specification](https://modelcontextprotocol.io/specification/2025-06-18), [rmcp](https://docs.rs/rmcp/3.16.0/rmcp/), [ADR 0002](0002-read-only-api.md), [ADR 0004](0004-standalone-web-server.md).
