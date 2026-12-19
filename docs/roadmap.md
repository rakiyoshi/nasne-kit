# Roadmap

Phase 0 RPC connectivity and the SDK/API/MCP/Web portions of Phase 1 are implemented. Regular verification uses loopback RPCs and synthetic mocks; a limited read-only text-display diagnostic was performed separately. Reservation writes remain mock-verified only. Check tasks off after implementation and verification, distinguishing mock checks from device checks. Add configuration, dependencies, and CI as each phase needs them.

## Phase 0 — RPC connectivity and development foundation

This phase does not require a nasne device. See [ADR 0001](adr/0001-rpc-connectivity.md) for the verified paths and limitations, and the [README](../README.md#rpc-development) for reproducible setup and checks.

- [x] Define a minimal unary RPC proto and generate Rust/TypeScript code with Buf. Commit generated files and pin tool/plugin versions and revisions.
- [x] Call a minimal `connectrpc` server from a Rust gRPC client and a Chromium Connect-ES client. `ConnectivityService/Echo` exercises transport only and accesses no device.
- [x] Record the proof-of-concept results in [ADR 0001](adr/0001-rpc-connectivity.md). The preferred runtime passes the required unary paths; tonic + tonic-web remains an unevaluated fallback.
- [x] Add the Cargo/Bun workspaces, tool configuration, and lockfiles actually needed. Document setup, generation, and startup in the README.
- [x] Add Rust fmt/clippy/test, Buf lint and generated-code drift checks, TypeScript typecheck/build, and browser RPC checks to CI. Run `buf breaking` when the PR base or previous push contains a Buf baseline; this initial schema establishes it.

**Acceptance criteria:** Clients generated in both languages from the same proto can call the server. Generation and validation are reproducible from a clean checkout. The chosen RPC implementation and its limitations are documented.

## Phase 1 — Device status and storage through every component

- [x] Implement device name, status, and HDD retrieval in the SDK. Record the provisional contract and public research in the [protocol investigation notes](protocol/status-storage.md), and add synthetic fixtures and loopback mocks. **Mock-verified only; device behavior remains unverified.**
- [x] Verify SDK behavior with mocks for success, missing fields, unknown values, device errors, HTTP errors, timeouts, invalid JSON, capacity bounds, response size limits, and redirect rejection. These endpoints implement no pagination.
- [ ] Have a human reviewer confirm methods, response types, status meanings, and capacity units against an authorized device using the manual scripts. Record model, firmware, and sanitized conclusions; keep captures private.
- [x] Implement `ListDevices`, `GetDeviceStatus`, `ListStorage`, and `GetStorageInfo`. Verify configured-device resolution, input/output limits, shared-token read authorization, deadlines, admission limits, error mapping and recovery with Rust gRPC, Connect JSON and Chromium binary Connect tests. See [ADR 0002](adr/0002-read-only-api.md). External authentication and TLS remain outside this local-only draft.
- [x] Implement MCP `get_device_status`/`get_storage_info` over RPC in its own container, independently of Web/API. Verify tool discovery, read-only behavior, RPC failures, and separation of stdio output from logs. See [ADR 0007](adr/0007-read-only-mcp.md). **Mock-verified only; stdio only, Streamable HTTP and real-client compatibility remain unverified.**
- [x] Show device status, exact capacity, and errors in Web with manual refresh. Verify environment-only server configuration, server-held credentials, types/builds, development and built-preview RPC connectivity, partial failures, and recovery with synthetic Chromium tests. See [ADR 0003](adr/0003-local-web.md). Hardware verification and production hosting remain open.
- [ ] Add Exporter `nasne_up`, capacity (total/used/free bytes), collection duration, and last-success timestamp. Verify device failure/recovery, units, labels, and independence from the API.
- [ ] Run the mock and components with Compose and add verification instructions to the README.

**Acceptance criteria:** Mock values reach the API, MCP, Web, and Exporter. When the mock stops, the API returns appropriate RPC errors and the Exporter emits `nasne_up=0`. The Exporter continues working when the API stops. Each component builds independently, CI passes, and unverified device behavior is identified.

## Phase 2 — Additional read operations

- [x] Add channels, paged recordings/reservations, and program details from SDK through ProgramService to Web. Public implementation evidence and synthetic verification are recorded in [program protocol notes](protocol/programs.md). **Real-device compatibility remains unverified.**
- [x] Implement a bounded binary EPG reader and a terrestrial/BS/CS Web guide with JST date/window selection. Verify token generation, EIT checksums, decompression limits, malformed data, and browser behavior with synthetic fixtures. See [ADR 0005](adr/0005-program-browsing.md).
- [ ] Confirm program endpoints, EPG variants, Japanese text, dates, and pagination against an authorized real device.
- [ ] Implement device-wide program search with `SearchPrograms`; current Web search only filters loaded data. Verify timestamps, time zones, search filters, and pagination.
- [ ] Investigate the availability and meaning of conflicts and recording failures. Expose only verified functionality.

**Acceptance criteria:** Each added feature has supporting evidence and success/failure checks. Unverified features are not described as implemented. Extract Core if composite logic needs sharing.

## Phase 3 — Reservation creation and cancellation

- [x] Implement `CreateReservation`/`CancelReservation` for future one-off programs, duplicate/conflict checks, and result confirmation by reading back after writes. Account for races with external clients.
- [x] Default to read-only; require a distinct write token on API/Web and log action/outcome without program metadata. Serialize writes and retain bounded process-local receipts for repeated operation IDs. See [ADR 0006](adr/0006-reservation-writes.md).
- [ ] Distinguish MCP read/write/destructive tools when implementing MCP.
- [x] Test failures, unknown outcomes, conflicts, authorization, stale selections, repeated requests, and completion after RPC deadlines with synthetic mocks.
- [ ] Confirm reservation writes against an authorized device with explicit permission for the exact create/cancel operation. No real-device write has been performed.

**Acceptance criteria:** Unauthorized writes are rejected. Operations with unknown outcomes are not blindly repeated. Design recording deletion separately.

## Phase 4 — Distribution and operations

- [ ] Prepare binaries, Web static files, and independent OCI images for distribution. Verify linux amd64/arm64 and Compose.
- [x] Add a thin Bun Web server and separate Web/API image and Compose definitions. Verify native behavior with synthetic Bun/Chromium tests and separate container builds/startup/RPC forwarding. Device reads in Compose and multi-architecture images remain unverified. See [ADR 0004](adr/0004-standalone-web-server.md).
- [ ] Document GHCR/Releases publishing, dependency and license checks, security reporting, and versioning.
- [ ] Add Helm and Kubernetes/Cloudflare Tunnel examples if needed, verifying each communication path actually used.

**Acceptance criteria:** Installation and upgrades work using the documented steps without requiring a particular homelab setup. Registry publication and production deployment remain separate, explicit actions.

## Future and open questions

Design an automatic recording Controller (including missed-recording prevention for schedule changes and specials), persistent recording rules, cross-device aggregation and per-device credentials on top of the existing multiple-device support ([ADR 0008](adr/0008-multiple-devices.md)), a shared EPG cache, standalone MCP, and a CLI when needed. Do not introduce a database or event infrastructure in advance.

External authentication and user-specific authorization, remote MCP compatibility, tunneled protocols, private API model differences, and terms of use remain unverified. Investigate them when implementing the relevant functionality and update the decisions and investigation notes.
