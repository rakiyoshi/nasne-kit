# Architecture and decisions

This document describes the target architecture. The read-only SDK is implemented with mock verification, and unary RPC connectivity is verified with Rust gRPC and browser Connect-ES clients. Device/Storage RPCs now expose those reads with shared-token authorization and mock verification. ProgramService adds channels, paged recordings/reservations, a bounded binary EPG read, and keyword search over cached guides ([ADR 0012](adr/0012-program-search.md)). ReservationService adds separately authorized, opt-in one-off and weekly reservation creation/cancellation with device conflict checks and read-back confirmation. The five-screen Web application consumes these operations, and an MCP server exposes the same reads and, with a separate write token, reservation changes; the Exporter remains planned. See [ADR 0002](adr/0002-read-only-api.md), [ADR 0005](adr/0005-program-browsing.md), [ADR 0007](adr/0007-read-only-mcp.md), and [ADR 0009](adr/0009-mcp-programs-and-reservations.md).

## Connections

```text
AI ──MCP──> nasne-mcp ────────────RPC──┐
Browser ──HTTP──> nasne-web ──Connect──┼──> nasne-api ──> nasne-sdk ──HTTP/JSON + binary EPG + SOAP──> nasne
External client ──────────────gRPC───┘
Prometheus ──scrape──> nasne-exporter ────────> nasne-sdk
```

The SDK is a shared library. The API and Exporter each embed it and connect directly to nasne. The Exporter operates independently of the API. Web, API, and MCP each run in their own container. MCP and Web call the API independently; browsers do not connect directly to nasne. The thin Bun Web server serves built assets and forwards same-origin Connect RPCs with an environment-supplied API token. Compose defines separate Web/API services; image builds, startup, and basic RPC forwarding are verified with synthetic configuration. MCP runs on demand over stdio in a separate container under a Compose profile. See [ADR 0004](adr/0004-standalone-web-server.md) and [ADR 0007](adr/0007-read-only-mcp.md).

For development, `dev:local` starts only the API container and runs Vite on the host using configuration exported in one shell. Vite and Bun share configuration validation and RPC access rules.

## Components

The SDK, synthetic fixtures, generated contracts, authenticated API with default read-only access, MCP server, and local Web dashboard currently exist. Other paths below are planned locations; create them when the first functionality is ready.

| Component | Planned path | Responsibility and first functionality |
| --- | --- | --- |
| SDK | `crates/nasne-sdk/` | Hide nasne-specific communication, data formats, model differences, and errors. Provide typed device status, HDD capacity, channels, recording/reservation pages, and EPG results |
| Protobuf contract | `proto/nasne/v1/` | Single source of truth for the external API. Device, Storage, Program, and Reservation services exist |
| Generated Rust types | `crates/nasne-proto/` | Types and service definitions generated from proto. Never edit by hand |
| API | `apps/api/` | Resolve one of up to 16 configured device IDs ([ADR 0008](adr/0008-multiple-devices.md)), require shared-token read access, validate inputs, and map SDK results/errors to RPC types |
| MCP | `apps/mcp/` | Thin `rmcp` stdio adapter over gRPC in a separate container. Read tools for devices, storage, channels, recordings, reservations, and guides; opt-in reservation tools; opt-in stateless Streamable HTTP |
| Web | `apps/web/` | TypeScript dashboard plus a thin Bun server for static assets and same-origin Connect forwarding. Separate image and Compose service; server-held credentials. Vite provides development/preview |
| TypeScript client | `packages/api-client/` | Generated proto types, RPC connection settings, and caller-supplied bearer authentication |
| Exporter | `apps/exporter/` | Prometheus `/metrics` backed directly by the SDK. Expose device reachability and capacity |
| Test data and server | `tests/fixtures/`, `tests/mock-nasne/` | Reproduce success, failure, and recovery using synthetic data only |
| Startup examples | `compose.yaml` | Separate Web/API services and an on-demand MCP service (`mcp` profile); mock container integration remains planned |

Keep composite operations such as program search, duplicate prevention, and conflict detection in the API's application/service module initially. Extract `crates/nasne-core/` when sharing becomes necessary. The SDK must not depend on RPC/MCP/Web types or user recording policies.

## Decisions and candidates

| Status | Decision |
| --- | --- |
| Agreed direction | Public monorepo, primarily Rust. Retain the existing MIT license |
| Agreed direction | Schema-driven external application API using Protobuf + Buf and ConnectRPC/gRPC. Do not add REST application endpoints. HTTP health/readiness/metrics endpoints are allowed |
| Agreed direction | Read-only initially, no database. Add CLI, Core, and Controller only when needed |
| Implemented foundation | Cargo and Bun workspaces with pinned tools and lockfiles. Independent binaries/OCI images and Compose remain planned |
| Candidate | Rust: Tokio, reqwest, serde, thiserror, tracing. Metrics: `prometheus-client` or similar |
| Implemented for local verification | MCP: official Rust SDK `rmcp` over stdio, calling the API with generated gRPC clients; see [ADR 0007](adr/0007-read-only-mcp.md) and [ADR 0009](adr/0009-mcp-programs-and-reservations.md). Opt-in Streamable HTTP; see [ADR 0010](adr/0010-mcp-streamable-http.md) |
| Accepted for unary RPC | `connectrpc` with direct Rust gRPC and browser Connect-ES clients; see [ADR 0001](adr/0001-rpc-connectivity.md). tonic + tonic-web remains a fallback |
| Implemented for local verification | Web: TypeScript, native DOM, Vite, Bun, and Connect-ES/Protobuf-ES. Thin standalone Bun server and separate Web/API container definitions; see [ADR 0003](adr/0003-local-web.md) and [ADR 0004](adr/0004-standalone-web-server.md) |
| Open | Dependency/tool versions, generation workflow, RPC details, configuration names beyond the first read-only API, and external authentication. Verify and document these when adopting them |
| Later | linux amd64/arm64, GHCR, and Helm if needed. k3s/Argo CD/Cloudflare Tunnel are optional deployment examples |

When confirming or changing a significant decision, record the context, alternatives, rationale, and verification results in `docs/adr/`. The RPC proof of concept is the first planned record.

## Implementation boundaries

- Reuse an HTTP client in the SDK. Bound timeouts, response sizes, page counts, and concurrency. Check device-specific errors even after HTTP success. Handle unknown fields and enum values, and do not replace meaningful missing values with zero. Never blindly retry a write whose outcome is unknown.
- Separate wire DTOs, public SDK models, and external Protobuf contracts as needed; convert at the API boundary. Never reuse proto field numbers; reserve deleted fields and use UNSPECIFIED for enum value 0. Verify timestamps, capacities, and pagination in both Rust and TypeScript.
- The API accepts configured device IDs, not arbitrary URLs. Restrict redirects to prevent unintended access to internal services. Do not expose internal IP addresses or raw responses in external errors.
- Default to local listening addresses. Require TLS and server-side authentication and authorization for external access. MCP tool annotations and UI controls do not enforce permissions. Streamable HTTP checks Host and Origin, holds no sessions, and requires a bearer token beyond loopback; expose it remotely only behind a proxy that provides TLS and user authentication. Send stdio logs to stderr and treat program text as data, never instructions.
- Prefer serving Web from the same origin. Verify Connect, MCP, and native gRPC connectivity through a tunnel separately.
- Exporter `nasne_up` describes device reachability and differs from Prometheus's own `up`. Do not present stale values as current after collection failures. Never use program names or IDs as labels. Use bytes for capacities and seconds for times.
- Investigate only devices authorized by their owners. Regular CI must not connect to real devices. Device write tests, including reservation creation, cancellation, and deletion, require explicit permission.
