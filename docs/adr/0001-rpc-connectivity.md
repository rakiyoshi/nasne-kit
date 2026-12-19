# ADR 0001: Use connectrpc for unary RPC

Status: accepted for unary connectivity, 2026-12-16. The `ConnectivityService/Echo` probe described below has since been removed; Device, Storage, Program, and Reservation RPCs now exercise the same transports.

## Context

The API must serve native Rust gRPC clients and browser Connect-ES clients from one Protobuf contract, without REST application endpoints or a mandatory translating gateway. The SDK remains independent of the RPC runtime. The connectivity check needs no device or device-feature placeholders.

## Decision

Use `connectrpc` 0.10.0 with the built-in HTTP server. Generate Rust buffa 0.9.2 messages and Connect service/client code, and Protobuf-ES 2.17.0 TypeScript messages/service descriptors from `proto/nasne/v1/connectivity.proto`. Connect-ES 2.4.1 consumes the generated descriptor. The sole unary method, `ConnectivityService/Echo`, returns caller-supplied text unchanged. It accepts empty text and rejects text over 1024 UTF-8 bytes with `InvalidArgument`. Transport bodies and decoded messages are capped at 16 KiB.

Generated code is committed in `crates/nasne-proto/src/gen/` and `packages/api-client/src/gen/`. Buf 1.76.0 orchestrates generation; remote Rust plugin versions and revisions are pinned in `buf.gen.yaml`, and the local TypeScript generator is pinned by `package.json` and `bun.lock`. No build script, local `protoc`, Buf module dependencies, or `buf.lock` is needed. Remote generation requires BSR connectivity; normal builds do not. A temporary-directory regeneration check detects content changes and missing/extra files. Generated unary dispatch code requires a narrowly scoped `clippy::match_single_binding` allowance.

The Rust client explicitly selects `Protocol::Grpc` and a plaintext HTTP/2-only transport. The browser selects the Connect protocol with binary Protobuf and a five-second default timeout. Vite forwards same-origin RPC requests during development without changing the protocol. The Rust client connects directly; no gateway is needed by the API.

## Verification

Verified locally on Linux x86_64 with Rust 1.93.0, Python 3.14.11, Bun 1.4.5, Node 26.15.0, and Playwright 1.66.0 Chromium:

The Rust checks and Chromium RPC tests also pass with Rust 1.100.1, the current toolchain pinned in `mise.toml`.

| Check | Result |
| --- | --- |
| Generated Rust client to actual loopback server over gRPC/HTTP/2 | Exact empty, Unicode, 1023-byte, and 1024-byte round trips |
| Rust input and transport limits | 1025-byte and multibyte-over-limit inputs return `InvalidArgument`; a 17 KiB payload returns `ResourceExhausted` |
| Generated TypeScript descriptor with Connect-ES in Chromium | Binary Connect POST succeeds through the development proxy for Unicode, empty text, and the 1024-byte boundary |
| Browser RPC error and fetch failure | Validation error and network error appear in the page; Send becomes available again |
| Schema, generated output, and builds | Buf lint/drift checks, Rust fmt/clippy/tests/doctests, Python tests, and TypeScript typecheck/build pass |
| Source-only copy without build outputs or node_modules | Frozen dependency installation, generation after deleting generated directories, all checks, and the documented Rust client command pass |
| Buf FILE breaking check against a local Git baseline | Unchanged schema passes; renumbering the text fields is rejected |

Tests use only synthetic text and loopback servers. No nasne requests were made. CI repeats these checks, and enables Buf FILE breaking checks when the comparison commit contains the initial schema.

## Alternatives

`tonic` plus `tonic-web` and Connect-ES's gRPC-Web transport remains the fallback if required features fail later. It was not implemented or benchmarked because the preferred runtime passed the required unary paths. REST and an external translation gateway do not satisfy the intended contract.

## Limitations

- Connect for Rust is pre-1.0; review runtime and generator upgrades together. It uses buffa rather than tonic's prost messages. Interoperability with an independently generated tonic client is not tested here.
- Only unary gRPC and browser Connect are verified. Streaming, gRPC-Web, TLS, cancellation/deadline propagation, compression, tunnels, and production load have not been evaluated. This decision does not assert their readiness.
- Both development servers bind to loopback. The proof of concept has no authentication/authorization, device configuration, or device RPCs. External serving requires the security work specified in the architecture.
- Cross-origin CORS and production static hosting are not implemented. The development proxy only provides the browser's same-origin path. A static Web build alone does not route RPC requests.
- Browser fetch failures can be reported by Connect-ES as `unknown` rather than `unavailable`; the UI displays the actual error. There are no automatic application retries.

## Sources

- [Connect for Rust getting started](https://connectrpc.com/docs/rust/getting-started/): generation and explicit gRPC client transport.
- [Connect for Rust gRPC compatibility](https://connectrpc.com/docs/rust/grpc-compatibility/): protocol support and the buffa/prost distinction.
- [connectrpc 0.10.0 API](https://docs.rs/connectrpc/0.10.0/connectrpc/): the pinned runtime API used by the build.
- [Connect-ES client usage](https://connectrpc.com/docs/web/using-clients/): generated service descriptors and browser clients.
- [Buf generation configuration](https://buf.build/docs/configuration/v2/buf-gen-yaml/): pinned plugin versions/revisions and output handling.
