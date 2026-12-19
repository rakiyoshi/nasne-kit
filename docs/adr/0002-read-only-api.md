# ADR 0002: Read-only Device and Storage API

Status: proposed first draft, 2026-12-17.

## Context

MCP and Web need one application contract above the independent SDK. Phase 0 established unary Connect and gRPC interoperability. The SDK currently implements four read endpoints with synthetic mocks; device behavior and capacity units remain provisional. This change exposes only those reads, with one explicitly configured device and no database.

## Decision

Keep the existing ConnectRPC runtime and generate Rust and TypeScript from `device.proto` and `storage.proto`. The API translates SDK models at the service boundary. Consumers do not know device origins, private HTTP paths, or SDK error formats.

| RPC | Result | Device requests |
| --- | --- | --- |
| `DeviceService/ListDevices` | Configured stable IDs | None; works while hardware is offline |
| `DeviceService/GetDeviceStatus` | Device ID, live name, optional tuning status | Name, then status |
| `StorageService/ListStorage` | Device ID, HDD IDs and optional raw flags | HDD list only |
| `StorageService/GetStorageInfo` | Device ID, one HDD's name and capacities | One explicitly selected HDD |

Device IDs contain 1-64 ASCII letters, digits, underscores or hyphens. The server resolves only its configured ID. Invalid IDs return `InvalidArgument`; syntactically valid unknown IDs return `NotFound`. No request can supply an origin. HDD IDs come from `ListStorage`; `storage_id` has explicit presence so forgetting it never silently selects disk zero. It accepts the SDK's full uint32 range. A disappearing disk or unknown device error code is not guessed to mean `NotFound`.

`ListDevices` returns configured identity, not reachability or a live device name. Status and name are sequential observations, not an atomic snapshot. A failed constituent read fails the entire RPC; no partial result or stale success is returned. There is no caching, background polling, automatic application retry, or capacity fan-out. This keeps failure behavior visible and lets each consumer choose when to refresh.

Presence is part of the public contract. Missing tuning data does not mean idle; missing capacity does not mean zero. Optional raw signed 64-bit states and flags retain unknown values without inventing enum meanings. Capacities retain the SDK's uint64 values, as `bigint` in TypeScript and decimal strings in Protobuf JSON. Byte units are provisional until hardware confirmation. Deleted field numbers must never be reused.

## Configuration and access

The binary requires all three environment variables before binding:

| Variable | Meaning |
| --- | --- |
| `NASNE_DEVICE_ID` | Stable public device ID |
| `NASNE_ORIGIN` | SDK HTTP origin, including the device status port; no credentials, non-root path, query or fragment |
| `NASNE_API_TOKEN` | Random secret, 32-128 ASCII bearer-token characters (`A-Z`, `a-z`, digits, `-_.~+/=`) |

Configuration validation sends no device requests and omits values from errors. The listener defaults to `127.0.0.1:8080`; optional `NASNE_API_BIND` accepts an IP address and port. The Docker image sets it to `0.0.0.0:8080` for container port forwarding, while Compose publishes only to host loopback. This does not authorize remote access. The API accepts one `Authorization: Bearer <token>` header, with a case-insensitive scheme and case-sensitive credential. Missing, wrong, or duplicate credentials return `Unauthenticated`. A head interceptor performs this check before reading the body or invoking the SDK, across Connect and gRPC. The token grants exactly the four read methods above; other methods fail closed with `PermissionDenied`. The comparison uses `subtle` because the standard library and existing dependencies offer no constant-time comparison primitive. This is the only new direct runtime dependency beyond wiring the existing SDK; Tokio's signal feature also adds its platform dependencies.

`ConnectivityService/Echo` remains a public, bounded, device-independent transport probe. It is not a hardware readiness check. There are no device write routes. Shared-token access is deliberately a single-reader permission, not user identities or per-device roles. Token rotation requires restart. External access, including forwarding this loopback port through a proxy or tunnel, requires a separate TLS and authentication/authorization design. Loopback binding alone does not secure a forwarded port. CORS, browser credential storage, login, and remote publication are outside this draft. The TypeScript helper keeps its caller-supplied token in memory and sends it as a header; never bake it into frontend bundles or URLs.

## Bounds and failure semantics

- Inbound bodies and decoded messages: 16 KiB. Device/HDD names: 1024 UTF-8 bytes. HDD lists: at most 64 entries; exceeding a limit fails explicitly rather than truncating results.
- At most four active Device/Storage read RPCs, including SDK queue wait, across both services. Further reads fail immediately with `ResourceExhausted`. Configuration listing and Echo remain available. The SDK serializes device HTTP requests and limits each response to 1 MiB.
- RPC default and maximum deadline: ten seconds, including both reads for status. Shorter client deadlines are honored; expiration drops handler work and releases the SDK queue and admission permit. Each SDK operation retains its five-second deadline including queue time. The TypeScript client defaults to ten seconds. No read outcome is retried automatically.
- Ctrl-C stops admission and drains active RPCs through the runtime's graceful shutdown API. SIGTERM retains the OS default behavior. Transport-wide connection limits and production load testing remain future work; the bounds above target personal homelab use.

| SDK failure | RPC code | Public message |
| --- | --- | --- |
| Timeout | `DeadlineExceeded` | Device request timed out |
| Transport failure or HTTP non-success (including redirects) | `Unavailable` | Device unavailable |
| Nonzero device error code | `FailedPrecondition` | Device rejected the read operation |
| Oversized device body or API response limit | `ResourceExhausted` | Size/entry limit exceeded |
| Invalid payload, capacity or mismatched HDD ID | `DataLoss` | Invalid device response |
| Invalid SDK configuration (unreachable after startup validation) | `Internal` | Invalid server device configuration |

Public failures never include raw responses, origins, names from failed reads, credentials, private HTTP status details, or unverified device codes. A subsequent request reads the device again, so recovery is observable without restarting the API.

## Verification

Tests use synthetic fixtures and loopback servers only. Rust generated clients exercise all four RPCs over native gRPC; Connect JSON checks field presence, full integer ranges, errors, input and output limits, duplicate credentials, and recovery. Admission tests saturate the shared four-request budget while configuration remains available. Short gRPC deadlines test queue release; stalled mocks test SDK timeout translation. Binary startup checks reject missing and invalid configuration without listening or printing secrets.

Chromium uses the exported TypeScript helper with binary Connect through Vite's same-origin proxy. It verifies real device/status/storage results from a synthetic mock, uint64 maximum as `bigint`, missing versus zero capacity, and authentication/validation errors. Existing Echo tests still cover transport boundaries and fetch failures. The browser mock binds only to loopback on port 64211 and serves synthetic test data. No test reads a user's device configuration.

These checks do not establish hardware compatibility, remote security, tunnel support, sustained load behavior, or production Web hosting. Keep the hardware confirmation task open in the roadmap.

## Alternatives and follow-up

A generic SDK proxy would expose private wire details and allow consumers to choose origins. An aggregate capacity RPC would add hidden fan-out and partial-failure policy before consumers need it. Neither is included. Token scopes, persistence, device writes, MCP tools, and a device dashboard are separate increments. The stable ID and per-disk contracts allow those callers to grow without depending on private device URLs. Multiple devices were later added without contract changes; see [ADR 0008](0008-multiple-devices.md).

Sources: [ADR 0001](0001-rpc-connectivity.md), [SDK protocol contract](../protocol/status-storage.md), [connectrpc interceptor API](https://docs.rs/connectrpc/0.10.0/connectrpc/interceptor/trait.Interceptor.html), [deadline policy](https://docs.rs/connectrpc/0.10.0/connectrpc/struct.DeadlinePolicy.html), [subtle comparison API](https://docs.rs/subtle/2.6.1/subtle/trait.ConstantTimeEq.html).
