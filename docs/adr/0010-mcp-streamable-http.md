# ADR 0010: Opt-in Streamable HTTP for MCP

Status: accepted, 2026-12-25. Verified on loopback with synthetic devices. No proxy, remote client, or real device was used.

## Context

[ADR 0007](0007-read-only-mcp.md) shipped stdio only, so each AI client had to start `nasne-mcp` itself. A long-running server is needed for clients that connect by URL. The architecture required authentication, Origin checks, and session handling to be settled first, because the server may hold a write credential ([ADR 0009](0009-mcp-programs-and-reservations.md)).

## Decision

Stdio stays the default. Setting `NASNE_MCP_BIND` serves the same tools at `/mcp` with `rmcp`'s Streamable HTTP service on `hyper`, without a web framework.

- **Stateless.** No session IDs are issued and replies are plain JSON. The tools never push messages, so sessions would only add state to hijack, exhaust, or lose on restart. `GET` returns 405.
- **Authentication.** `NASNE_MCP_TOKEN` is a static bearer token compared in constant time before the request body is read. Startup fails if the address is not loopback and no token is set, or if the token equals an API token, so MCP clients never hold a credential the API accepts.
- **Loopback without a token** is allowed, with a startup warning. This supports a sidecar proxy that authenticates users itself and cannot add a header, the same trust boundary as `nasne-web` behind its tunnel. Any process on that host or Pod can then use the tools.
- **Host and Origin.** `Host` must be a loopback name or listed in `NASNE_MCP_ALLOWED_HOSTS`; wildcards are refused. Every request with an `Origin` header is rejected. Together these stop DNS rebinding and cross-site requests from web pages, including against a loopback server without a token. Browser-based MCP clients are therefore unsupported.
- **Limits.** 64 KiB request bodies, 64 connections, and ten seconds to receive headers. The API's own admission limits still apply. Shutdown gives open requests up to twenty seconds; the API finishes an accepted write even if its caller disconnects.
- **Out of scope:** TLS, OAuth, per-user authorization, and rate limiting. A proxy must provide TLS and user authentication before remote exposure. One token gives every client the same tools; run separate processes for read-only and writing clients.

Compose adds `nasne-mcp-http` under its own profile, published on loopback only. The token is not a required Compose variable, because that would break unrelated services; the server itself refuses to start without it.

`hyper`, `hyper-util`, `http-body-util`, and `subtle` become direct dependencies and were already locked. `rmcp`'s HTTP feature adds `sse-stream`, `rand`, `rand_core`, and `chacha20`.

## Verification

Tests cover a stateless handshake and tool call, missing, wrong, duplicated, and API credentials, foreign hosts, every Origin including the server's own, unknown paths, oversized bodies, `GET`, graceful shutdown, configuration errors, and the built binary's logs. Manually, Claude Code connected to the built binary with the token and failed without it, and a reservation was created and cancelled over HTTP against `tests/rpc/mock-nasne.mjs`.

Operation behind Cloudflare Access or another proxy, and connections from hosted AI clients, remain unverified. Hosted clients commonly require OAuth, which this server does not provide.
