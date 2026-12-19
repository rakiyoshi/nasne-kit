# ADR 0004: Separate Web, API, and MCP containers

Status: accepted, 2026-12-18. Bun behavior and separate Web/API container builds/startup are verified with synthetic inputs.

## Decision

Run Web, API, and the future MCP server in separate containers. The Rust API serves RPCs only. Web and MCP call the API independently; neither embeds it nor routes through the other. MCP is implemented separately; see [ADR 0007](0007-read-only-mcp.md).

Use the existing Bun runtime for a small Web server in `apps/web/server.mjs`. It serves Vite build output and forwards only the four existing Device/Storage read RPCs and the public Echo probe. No Web framework or runtime dependency is added. Vite remains the development server; its preview command remains a local build check.

Share API configuration validation and RPC access rules between Bun and Vite. Connection settings and the API token come from the Web process environment, never from browser inputs or built assets. The browser uses same-origin Connect; the Web server adds its token only when an allowed read request has no explicit authorization. It forwards only Connect request headers, not browser cookies. Response forwarding retains the status, content type, and body, sets `no-store`, and does not pass cookies, CORS, or redirect headers to the browser.

Reject unexpected Host/Origin/Fetch Metadata, non-POST RPCs, unknown methods, and RPC query strings before contacting the API. Upstream redirects are rejected. Request bodies are limited to 16 KiB and upstream requests to twelve seconds. Failures return a generic Connect error without connection details. Build output is indexed at startup; request paths never become filesystem paths. Only indexed files are served, with GET/HEAD and no-cache semantics; missing paths return 404. The current dashboard uses no history-based SPA routes.

The Bun listener defaults to `127.0.0.1:5173`. `NASNE_WEB_HOST` and `NASNE_WEB_PORT` control its binding. An optional `NASNE_WEB_ORIGIN` supplies the exact browser-facing HTTP(S) origin when it differs from `http://127.0.0.1:<bound-port>`. It is an allowed-origin setting, not a login system. These settings are used only by the Bun server. SIGINT/SIGTERM stop the server and close active requests.

With the default origin, GET/HEAD page requests for `localhost:<bound-port>` redirect to `127.0.0.1:<bound-port>`, preserving the path and query. This prevents loading a dashboard whose subsequent RPCs would fail the Host check. RPC requests remain subject to the same strict checks; explicit public origins are not redirected.

The Web image builds assets with pinned Bun and the frozen workspace lockfile. Its runtime contains only Bun, built assets, and the two server files, runs as the non-root `bun` user, and receives API settings at startup. Compose runs `nasne-web` and `nasne-api` separately. Web reaches `http://nasne-api:8080` over the Compose network; host ports 5173 and 8080 are published only on loopback. `dev:local` continues starting only the API container before host Vite, avoiding a Web port conflict.

## Verification and limits

Bun tests cover static files/HEAD, inaccessible private paths, binary forwarding, token injection, explicit credentials, public Echo, stripped cookies/CORS, rejected requests, redirects, API failure/recovery, oversized bodies, deadlines, and startup validation. Chromium runs the existing dashboard checks against development Vite, Vite preview, and Bun with the synthetic API. Separate Web/API images were built and run locally with a synthetic device ID and an unreachable device origin (`http://127.0.0.1:9` inside the API container). Container checks verify non-root Web execution, built assets, token injection, explicit credentials, Echo, rejected Origin, and inaccessible server files. CI builds both images.

This provides independent Web packaging for local use. Hardware behavior, external access, browser user authentication, TLS, and MCP transport/security remain unverified. Container checks establish packaging and RPC forwarding, not end-to-end device reads in Compose. No actual device was contacted.

References: [local Web behavior](0003-local-web.md), [Bun HTTP server](https://bun.sh/docs/runtime/http/server), [Bun fetch](https://bun.sh/docs/runtime/networking/fetch).
