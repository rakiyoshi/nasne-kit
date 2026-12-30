# nasne-kit

A collection of tools built on an independent SDK for nasne's LAN HTTP API, for use by AI clients, web browsers, external programs, and monitoring systems. This is an unofficial project with no manufacturer affiliation.

The goal is to inspect device status, storage, channels, programs, recordings, and reservations, then support reservation creation and cancellation. The project targets personal homelab use without requiring any particular infrastructure.

## Current status

**The SDK, authenticated API, and five-screen Web application are implemented with synthetic mock verification.** Web provides Overview, Recordings, Program guide, Reservations, and Devices. Browse recording/reservation pages and details, filter the loaded recording page, scroll through full-day terrestrial/BS/CS schedules by JST date, and search all stored dates and bands by keyword. Program data comes through the API; the deployed application contains no sample programs or thumbnails. Opt-in reservation creation/cancellation is implemented for one-time and weekly reservations, with conflict checks and read-back confirmation. An MCP server (stdio or opt-in HTTP) exposes every API read, and opt-in reservation creation/cancellation, as tools. One API can serve up to 16 devices; Web combines their recordings, reservations, program guides, and storage, with a recording-device choice for each guide program. Playback and Exporter remain unimplemented.

A thin Bun server serves built assets and forwards same-origin Connect calls to the separate Rust API container. Rust gRPC and browser clients share generated Protobuf contracts. Real-device compatibility, including binary EPG retrieval and decoding, remains unverified. See [program protocol evidence and limits](docs/protocol/programs.md) and [ADR 0005](docs/adr/0005-program-browsing.md).

## Where to start

1. Read the [architecture and decisions](docs/architecture.md) for component responsibilities and dependency direction.
2. Track remaining work in the [roadmap](docs/roadmap.md). Use its tasks and acceptance criteria to track progress.
3. Record evidence and verification results in the [protocol investigation notes](docs/protocol/README.md) when implementing nasne communication.

The SDK can be developed independently of the application API and does not depend on RPC types or frameworks. For local browser verification, follow the setup below. The next integration work is the Exporter. See the [API design](docs/adr/0002-read-only-api.md) for its contract and failure semantics.

## RPC development

Install [mise](https://mise.jdx.dev/getting-started.html), then run from the repository root:

```sh
mise trust
mise install
mise exec -- bun install --frozen-lockfile
mise exec -- bun run lint:proto
mise exec -- bun run generate
mise exec -- bun run check:generated
mise exec -- bun run --no-env-file typecheck
mise exec -- bun run --no-env-file build
```

`mise.toml` pins Rust, Python, Bun, and Node (used by the TypeScript tools). `Cargo.lock` and `bun.lock` pin dependency resolution. Buf CLI and Protobuf-ES are exact development dependencies; `buf.gen.yaml` pins remote Rust plugins and their revisions. Generation needs network access to the Buf Schema Registry, but no `protoc` installation or Buf account. All generated Rust/TypeScript files are committed and must not be edited manually. Regular Cargo and Web builds use those files without running generators. Drift checks regenerate into a temporary directory and detect changed, missing, and extra files without modifying the checkout.

### Local Web development with the Docker API

Use Docker Compose for the API and run Vite on the host. Vite applies frontend source changes immediately, while the API uses the existing container setup. Install Docker with the Compose plugin and the mise tools above, then export configuration once in the same terminal:

```sh
export NASNE_DEVICE_ID=primary
export NASNE_ORIGIN=http://HOST:64210
export NASNE_API_TOKEN="$(openssl rand -hex 32)"
export NASNE_API_ORIGIN=http://127.0.0.1:8080
mise exec -- bun run --no-env-file dev:local
```

Replace `HOST` with the authorized device's LAN address. The device must be reachable from the API container; `127.0.0.1` inside that container refers to the container itself. The command builds/starts only `nasne-api` with Compose, then runs the Web server in the foreground. Both receive the same exported token, so no secret needs to be copied between terminals or read from a settings file. Export all four variables as shown; shell values override any API `.env` values. The Web server does not load `.env` files.

The helper also forwards the API variables, including the optional `NASNE_MEDIA_ORIGIN`, through `WSLENV` when using the Windows Docker CLI from WSL, preserving existing entries. Docker Desktop's engine must be running; if Compose fails, the helper exits before starting Web.

Open [http://127.0.0.1:5173](http://127.0.0.1:5173). The Web proxy calls the API through its published host port; `NASNE_API_ORIGIN` must use the host address, not `http://nasne-api:8080`. Opening the page or pressing Refresh sends read-only device requests. Change Web/client sources to see Vite's live updates. If API sources change, stop Vite and rerun `dev:local` to rebuild the API image.

Ctrl-C stops the Web server and leaves the API running. Stop the API or inspect its logs separately:

```sh
docker compose stop nasne-api
docker compose logs -f nasne-api
```

If the API is already running through Compose, start just the frontend with `mise exec -- bun run --no-env-file dev` after exporting `NASNE_API_ORIGIN` and the API's existing `NASNE_API_TOKEN`. Using a new random token only for Web causes authentication failures. Keep `bun run --no-env-file dev` for frontend-only restarts; it does not rebuild or restart the API.

### Mock-only Web verification

Use three terminals for mock-only verification. First, start the synthetic device:

```sh
mise exec -- node tests/rpc/mock-nasne.mjs
```

Generate a secret with `openssl rand -hex 32` and set the same value in both server terminals. In the second terminal, start the API:

```sh
export NASNE_DEVICE_ID=local
export NASNE_ORIGIN=http://127.0.0.1:64211
export NASNE_MEDIA_ORIGIN=http://127.0.0.1:64211
export NASNE_SCHEDULE_ORIGIN=http://127.0.0.1:64211
export NASNE_API_TOKEN='<generated secret>'
mise exec -- cargo run --locked -p nasne-api
```

In the third terminal, start the Web server:

```sh
export NASNE_API_ORIGIN=http://127.0.0.1:8080
export NASNE_API_TOKEN='<same generated secret>'
mise exec -- bun run --no-env-file dev
```

Open [http://127.0.0.1:5173](http://127.0.0.1:5173). Overview reads status/storage and shows the first four recordings/reservations. A prominent reservation warning panel reports missing target programs (`eventId=65536`) and conflicts (`conflictId>0`, with the raw code). It checks up to 16 pages of 64 reservations per device and reports incomplete checks on failure or at the limit. These warning meanings follow public observations and remain unverified on hardware. Navigation loads the selected view; **Refresh** repeats its reads. There is no polling or automatic retry. Cached program guides revalidate in the background when requested. Failed sections clear old values and show errors while successful sections remain visible. Missing values show **Unknown**, zero remains zero, and IDs and uint64 capacities retain their exact values. Status and genre codes are shown as reported.

Program guide browsing caches the full schedule per device and broadcast band in API memory for up to 24 hours after a successful fetch. Reopening the guide or changing its date/time window returns the cached schedule immediately and revalidates it in the background, with one refresh per key at a time. Successful refreshes replace the snapshot; failures preserve unexpired data. Initial loads, expired entries, and API restarts require a device fetch. The Refresh button follows the same policy; background updates appear on the next guide read. Reservation checks always use live device data.

**Search all upcoming programs** in Program guide searches titles and descriptions on every stored date, in all bands or one, across all devices. Separate keywords with spaces; all of them must match. Full-width/half-width forms and letter case are equivalent, while hiragana, katakana, and kanji spellings are not. Results are sorted by start time and include programs on air now; **Show more** adds the next 32 per device. Selecting a result opens the same details and reservation action as the schedule. If a device or band cannot be read, the search is marked incomplete. The first search after an API restart reads every band and takes longer. Searches use the same cached schedules and revalidate those older than ten minutes. **Refresh** reloads the schedule, not the search. See [ADR 0012](docs/adr/0012-program-search.md).

The Web interface supports English and Japanese. It initially follows the browser language, with English as the fallback. Use the language selector in the header to switch; the selection is saved in browser storage when available. Dates remain in JST, and program titles, descriptions, and device names are shown as supplied by the device.

Recordings and reservations read up to 32 items per device on each page and sort the combined page by start time (newest recordings first, earliest reservations first). Each device keeps its own pagination cursor. Rows and details identify the source device; matching IDs on different devices remain separate. Search and sorting apply to the loaded page, rather than the entire collection. Recording search and genre filters apply only to the loaded page. **Search this day** in Program guide filters the selected JST day by program or channel. The schedule scrolls vertically through all 24 hours, with channels across the top and time running downward at actual start times/durations. Channel headings and the time axis stay visible while scrolling. Today opens at the current hour. A red current-time line updates every 15 seconds when the current time falls inside the displayed day. Small screens can scroll horizontally through channels. Times are shown in JST. Program details expose reservation actions when write access is configured. See [browsing behavior and limits](docs/adr/0005-program-browsing.md).

To verify an authorized real device, stop the API, change `NASNE_ORIGIN` to `http://HOST:64210`, unset `NASNE_MEDIA_ORIGIN` (or leave it empty), and restart. The media origin defaults to the same host on port 64220; set it explicitly only when using a proxy with different ports. Browsers never receive these addresses. Opening a view or pressing Refresh sends read-only device requests, including the EPG query POST. Hardware compatibility is still unverified.

The Web workflow uses these process environment variables for connection and authentication settings:

| Variable | Process | Meaning |
| --- | --- | --- |
| `NASNE_DEVICE_ID` | API | Stable public device ID |
| `NASNE_DEVICES` | API | Optional JSON array for several devices; replaces the four single-device variables. See [Multiple devices](#multiple-devices) |
| `NASNE_ORIGIN` | API | Device HTTP origin, including its status port |
| `NASNE_MEDIA_ORIGIN` | API | Optional HTTP origin for recording/reservation reads; empty or unset selects the status host on port 64220 |
| `NASNE_SCHEDULE_ORIGIN` | API | Optional SOAP HTTP origin; empty or unset selects the status host on port 64230 and fixed `/XSRS` path |
| `NASNE_API_WRITE_TOKEN` | API and Web | Optional distinct random bearer token; enables reservation writes when configured on both servers |
| `NASNE_API_ORIGIN` | Web | Required HTTP(S) API origin, e.g. `http://127.0.0.1:8080`; no credentials, non-root path, query, or fragment |
| `NASNE_API_TOKEN` | API and Web | The same random secret, 32-128 bearer-token characters |

The Web server reads no connection settings file and provides no browser settings form. Vite `.env` loading is disabled; use Bun's `--no-env-file` flag as shown to disable its own automatic `.env` loading too. Do not put credentials in `VITE_*` variables. Invalid or missing Web configuration fails at startup without printing values. Restart servers after changing their environment.

The browser calls same-origin Connect RPCs without a token. The local Web proxy adds the server-held token only for the nine allowed Device/Storage/Program read methods; explicit client credentials are preserved. It rejects cross-origin requests, unexpected host headers, non-POST requests, and unknown RPC paths. It follows no upstream redirects. Credentials are never stored in browser storage, URLs, HTML, or built assets. Builds need no device configuration or secrets. See the [local Web design](docs/adr/0003-local-web.md).

To verify built assets, stop the Web development server and run the following with the same Web environment:

```sh
mise exec -- bun run --no-env-file build
mise exec -- bun run --no-env-file preview
```

The preview serves the dashboard and the same authenticated RPC proxy at [http://127.0.0.1:5173](http://127.0.0.1:5173). Serving `dist/` alone does not provide the proxy. Development and preview bind only to loopback. Vite preview is a local build check. For a standalone Web process, use the Bun server below. External access, TLS, and browser user authentication still require a separate deployment design.

### Standalone Bun Web server

With the same `NASNE_API_ORIGIN` and `NASNE_API_TOKEN` exported, build the frontend and start its own server:

```sh
mise exec -- bun run --no-env-file build
mise exec -- bun run --no-env-file start
```

Open [http://127.0.0.1:5173](http://127.0.0.1:5173). Stop Vite first; both default to port 5173. Bun serves only the built files and forwards the existing allowed Connect RPCs. API credentials stay in the server process. The API does not serve frontend files. No additional runtime package or Web framework is required.

Optional Bun-only settings are `NASNE_WEB_HOST` (default `127.0.0.1`), `NASNE_WEB_PORT` (default `5173`; zero selects a free port), and `NASNE_WEB_ORIGIN` (the exact browser-facing HTTP(S) origin; defaults to `http://127.0.0.1:<bound-port>`). The allowed origin controls Host/Origin checks; it does not authenticate remote users. These settings do not change Vite's binding. Restart Bun after rebuilding assets. SIGINT and SIGTERM stop it.

With the default origin, opening Web at `http://localhost:5173` redirects to `http://127.0.0.1:5173` before loading the dashboard. RPC requests still require the exact allowed origin; an existing page opened through another hostname can show `PermissionDenied` until it is reopened at the allowed URL. An explicit `NASNE_WEB_ORIGIN` disables this localhost redirect.

Web, API, and MCP are separate processes/containers. MCP calls the API directly, not through Web. See [ADR 0004](docs/adr/0004-standalone-web-server.md) and [MCP server](#mcp-server).

### Reservation writes (opt-in)

Leave `NASNE_API_WRITE_TOKEN` empty to keep reservation writes disabled. To enable them, generate a new secret with `openssl rand -hex 32`, set `NASNE_API_WRITE_TOKEN` in `.env` to that value (different from `NASNE_API_TOKEN`), and rebuild/restart both services with `docker compose up --build -d`. Compose gives the same write credential to Web and API. For host Web development, export it in the same shell used by `dev:local`. Credentials remain on the servers.

In Program guide, select a future program, choose one time (default) or weekly under **Repeat**, choose **Reserve program**, review the weekday, time (JST), and DR / internal-HDD settings, then confirm. In Reservations, open a future one-time entry and choose **Cancel reservation**, or open a weekly entry that is not on air and choose **Cancel weekly series**, then confirm. Cancelling a weekly entry removes the whole series, not just one broadcast. The API checks current guide/reservation state, duplicate programs and device-reported conflicts before dispatch; it reads back the result before reporting success. Recording deletion, active-recording cancellation, and force-overriding conflicts are not implemented. Other repeat rules are display only, and a rule that cannot be read is shown as unknown and cannot be cancelled in Web. Weekly reservations need an API of the same version or newer. See [ADR 0013](docs/adr/0013-web-weekly-reservations.md).

If a result is unknown, inspect the current reservation list before making any new attempt. The UI does not resend automatically. API clients must reuse the same `operation_id` and payload to obtain the existing receipt; a reused ID with a changed payload is rejected. Receipts are kept for the API process lifetime (maximum 4,096 operations) and are not durable across restarts. Do not restart an uncertain operation and blindly submit it under a new ID. See [ADR 0006](docs/adr/0006-reservation-writes.md) and the [provisional SOAP contract](docs/protocol/reservation-writes.md).

Write tests use synthetic devices only: `bun run test:writes`. They use the same dedicated test ports as `test:rpc`, so run these commands sequentially. No real-device write has been performed. Hardware/firmware compatibility and this increment's container rebuild remain unverified; Docker Desktop was unavailable during the container check.

### RPC probes and browser checks

A generated Rust client calls the API directly over gRPC/HTTP/2:

```sh
mise exec -- cargo run --locked -p nasne-api --example grpc
```

Run it with `NASNE_API_TOKEN` set to the API's read token. Expected output: the configured device ID. All RPCs require the configured bearer token. There is no TLS or remote-user authentication; do not forward these listeners for external access. See [ADR 0001](docs/adr/0001-rpc-connectivity.md) for transport decisions and [ADR 0002](docs/adr/0002-read-only-api.md) for the API contract.

Run the browser checks after installing Chromium (on Linux, use `install --with-deps chromium` if system libraries are missing). Tests start and stop their own servers on ports 28080 (API), 25173 (development), 25174 (built preview), 25175 (Bun Web), and 64211 (synthetic device), separately from the normal Compose listeners:

```sh
mise exec -- bun x playwright install chromium
mise exec -- bun run --no-env-file test:web-server
mise exec -- bun run --no-env-file test:rpc
mise exec -- bun run --no-env-file test:multi-device
```

CI runs only the workflows affected by a pull request's changed paths. Rust checks include the API/MCP image builds; TypeScript checks include the Web image and Chromium RPC tests. Python scripts and Protobuf contracts have separate workflows. `buf breaking` compares against the PR base when that commit contains `buf.yaml`; the initial schema establishes the first baseline. See [CI scope and repository layout](docs/ci.md) for triggers and dependency boundaries.

## Run Web and API in separate containers

Install Docker with the Compose plugin, then prepare local configuration:

```sh
cp .env.example .env
openssl rand -hex 32
```

Edit `.env`: replace `HOST` with the authorized device's LAN address and paste the generated token into `NASNE_API_TOKEN`. The device must be reachable from the container; `127.0.0.1` refers to the container itself. `.env` is ignored by Git and excluded from the Docker build context.

```sh
docker compose up --build -d
docker compose logs -f nasne-web nasne-api
# Stop and remove the containers:
docker compose down
```

Open Web at [http://127.0.0.1:5173](http://127.0.0.1:5173). The `nasne-web` container runs Bun and reaches `http://nasne-api:8080` on the Compose network. It serves frontend assets and forwards allowed Connect calls. The API runs in its own container and serves only RPCs. MCP is a third independent container started on demand; see [MCP server](#mcp-server). Stop host Vite/Bun first to free port 5173.

`docker compose up -d` also builds missing images on the first start. Use `--build` after source changes to avoid reusing an older image. The Web container serves the five-screen application, with reservation writes disabled by default. The original [design prototype](docs/design-mock/README.md) remains a separate artifact; the live application uses API data.

The API is available at `http://127.0.0.1:8080` over Connect and gRPC. List the configured device without contacting hardware:

```sh
curl --fail-with-body http://127.0.0.1:8080/nasne.v1.DeviceService/ListDevices \
  -H 'Content-Type: application/json' \
  -H 'Connect-Protocol-Version: 1' \
  -H "Authorization: Bearer $NASNE_API_TOKEN" \
  -d '{}'
```

The response lists the configured device IDs. Every RPC requires the configured bearer token. Compose requires the token plus either `NASNE_DEVICE_ID`/`NASNE_ORIGIN` or `NASNE_DEVICES`, read from `.env` or the shell; the API rejects missing or ambiguous device configuration at startup. Stop any native API process using port 8080 first.

To start only the API, use `docker compose up --build -d nasne-api`. The development helper does this before starting host Vite.

To use the API image directly with the same `.env`:

```sh
docker build -t nasne-api .
docker run --rm --env-file .env -p 127.0.0.1:8080:8080 nasne-api
```

The image uses a [multi-stage Rust build](https://hub.docker.com/_/rust), the Rust version pinned in `mise.toml`, and `Cargo.lock`; it needs no host Rust installation or code generation. It runs the binary as a non-root user and uses SIGINT for graceful shutdown on `docker stop`. Inside the container, `NASNE_API_BIND=0.0.0.0:8080` allows Docker's port forwarding; Compose publishes only on the host's loopback interface. Keep this local-only setup private; remote access requires TLS and a separate access-control design.

The separate Web image uses `apps/web/Dockerfile` and pinned Bun, builds assets using the frozen workspace lockfile without credentials, and runs as the non-root `bun` user. Its runtime contains only Bun, server files, and built assets. Compose injects its API origin/token at startup and publishes Web only on loopback. It does not receive the device origin or device ID.

**Verification:** native Bun/Chromium tests pass with synthetic data, including program browsing. Separate Web/API images build and start with both `up --build -d` and `up -d`. In an isolated Compose project with a synthetic device container, four Chromium cases pass for overview/reservation details, recording search/filtering/pagination, binary guide browsing, and error recovery. Container smoke checks also pass for static assets, non-root Web execution, RPC forwarding, authentication, and rejected requests. Test containers are removed afterward. CI builds both application images. Real-device compatibility remains unverified; container tests contact synthetic devices only.

## Releases and published images

Each container image is versioned and released on its own, with tags such as `api@v0.0.1`, `web@v0.0.1`, and `mcp@v0.0.1`.

1. Every push to `main` runs [Release Drafter](https://github.com/release-drafter/release-drafter) once per image. It keeps one draft release per image and lists only merged pull requests that change files built into that image; the paths are in `.github/release-drafter/<image>.yml`.
2. Pull request labels choose the next version: `breaking` or `major` bumps the major version, `feature`, `enhancement`, or `minor` bumps the minor version, and anything else bumps the patch version. Add `skip-changelog` to leave a pull request out. Renovate labels its pull requests `dependencies`.
3. Publishing a draft creates its tag. The `Publish image` workflow then builds that image from the tag and pushes it to the GitHub Container Registry:

```sh
docker pull ghcr.io/rakiyoshi/nasne-kit/api:0.0.1
docker pull ghcr.io/rakiyoshi/nasne-kit/web:0.0.1
docker pull ghcr.io/rakiyoshi/nasne-kit/mcp:0.0.1
```

A stable release also updates the `MAJOR.MINOR`, `MAJOR` (from 1.0.0), and `latest` tags; a prerelease publishes only its exact version. New API, Web, and MCP releases support both `linux/amd64` and `linux/arm64` under the same tags. Docker automatically selects the matching image for your host. To add another image, create `.github/release-drafter/<image>.yml`, add the image to the matrix in `.github/workflows/release-drafter.yml`, and map it to its Dockerfile in `.github/workflows/publish-image.yml`.

## MCP server

`nasne-mcp` is an [MCP](https://modelcontextprotocol.io/) server for AI clients. It speaks stdio by default, or Streamable HTTP when configured, and calls the API over gRPC; it never contacts the device directly. It is read-only unless you give it the API's write token.

| Tool | Arguments | Result |
| --- | --- | --- |
| `list_devices` | none | Configured device IDs and whether the API accepts reservation changes, without contacting hardware |
| `get_device_status` | optional `device_id` | Device name and raw tuning status |
| `get_storage_info` | optional `device_id`, optional `storage_id` | Name, capacities, and raw flags for every listed HDD, or one selected HDD |
| `list_channels` | `broadcasting_type`, optional `device_id` | Channels of one band (2 = terrestrial, 3 = BS, 4 = CS) |
| `list_recordings` | optional `device_id`, `offset`, `page_size` | One page of recordings (default 32, at most 64) |
| `list_reservations` | optional `device_id`, `offset`, `page_size` | One page of reservations with their `recurrence` (`null` if it could not be read) |
| `get_program_guide` | `broadcasting_type`, `start_time`, `end_time`, optional `device_id`, `service_id` | Up to 256 programs overlapping a window of at most 24 hours |
| `search_programs` | `query`, optional `device_id`, `broadcasting_types`, `service_id`, `start_time`, `end_time`, `offset`, `page_size` | One page of programs whose title or description contains every keyword, over all stored dates and bands (default 32, at most 64) |
| `create_reservation` (opt-in) | Program fields from `get_program_guide` or `search_programs`, optional `device_id`, `recurrence` (`once` or `weekly`) | ID of the confirmed one-time or weekly reservation (DR, internal HDD) |
| `cancel_reservation` (opt-in) | `reservation_id` and program fields from `list_reservations`, optional `device_id`, `recurrence` (`once` or `weekly`) | ID of the reservation confirmed absent |

`device_id` may be omitted while the API has one configured device; with several, call `list_devices` and pass one of its IDs. Results are structured JSON; `null` means unknown, 64-bit values are decimal strings, and times are RFC 3339 (arguments need an offset; results use JST). Except for bands that `search_programs` could not read, any failed read fails the whole call with a fixed message such as `the device or the API is unavailable (unavailable)`. Guide results can be large, so prefer a few hours or one `service_id`. When `search_programs` returns `complete: false`, matches may be missing from the bands in `unavailable_broadcasting_types`; it needs an API of the same version or newer. See [ADR 0012](docs/adr/0012-program-search.md) for its matching rules. See [ADR 0007](docs/adr/0007-read-only-mcp.md) and [ADR 0009](docs/adr/0009-mcp-programs-and-reservations.md).

Configuration: `NASNE_API_TOKEN` (required, the API's read token), `NASNE_API_ORIGIN` (default `http://127.0.0.1:8080`, `http://host[:port]` only), and optional `NASNE_API_WRITE_TOKEN`. Standard output carries only JSON-RPC; logs go to stderr. Closing stdin stops the server.

The two reservation tools are not listed unless `NASNE_API_WRITE_TOKEN` is set to the API's write token (see [Reservation writes](#reservation-writes-opt-in)). An AI client can then change recording reservations, so keep its confirmation prompt enabled for these tools. If a tool reports an unknown outcome, check `list_reservations` before any new attempt.

A weekly reservation is one entry that the device moves to the next broadcast. Cancelling it with `recurrence: "weekly"` removes the whole series; one week cannot be skipped. `recurrence` defaults to `once`, which never cancels a series. Daily, Monday-Friday, and Monday-Saturday series are listed but cannot be changed. Weekly reservations need an API of the same version or newer. See [ADR 0011](docs/adr/0011-weekly-reservations.md).

With the API running natively, build the binary and register it with your MCP client as a stdio command:

```sh
mise exec -- cargo build --locked --release -p nasne-mcp
```

```json
{
  "mcpServers": {
    "nasne": {
      "command": "/path/to/nasne-kit/target/release/nasne-mcp",
      "env": { "NASNE_API_TOKEN": "<the API read token>" }
    }
  }
}
```

With Compose, the `nasne-mcp` service is in the `mcp` profile, so `docker compose up` does not start it. Build it once, keep `nasne-api` running, and let the MCP client start a container per session from the repository directory:

```sh
docker compose --profile mcp build nasne-mcp
```

```json
{
  "mcpServers": {
    "nasne": {
      "command": "docker",
      "args": ["compose", "--project-directory", "/path/to/nasne-kit", "run", "--rm", "-i", "-T", "nasne-mcp"]
    }
  }
}
```

The container reads `NASNE_API_TOKEN` from `.env` and reaches `http://nasne-api:8080` on the Compose network. To offer the reservation tools there, set `NASNE_MCP_WRITE_TOKEN` in `.env` to the same value as `NASNE_API_WRITE_TOKEN`; enabling writes for Web alone does not enable them for MCP. The container opens no ports.

### MCP over HTTP

Set `NASNE_MCP_BIND` to keep `nasne-mcp` running as a Streamable HTTP server at `/mcp` instead of using stdio.

| Variable | Meaning |
| --- | --- |
| `NASNE_MCP_BIND` | IP address and port, such as `127.0.0.1:8000`. Empty selects stdio |
| `NASNE_MCP_TOKEN` | Bearer token that clients must send. Required unless the address is loopback; must differ from the API tokens |
| `NASNE_MCP_ALLOWED_HOSTS` | Comma-separated `host[:port]` names accepted in the `Host` header besides `localhost`, `127.0.0.1`, and `::1` |

With Compose, set `NASNE_MCP_TOKEN` in `.env` to a new `openssl rand -hex 32` value and start the separate service, published on loopback only:

```sh
docker compose --profile mcp-http up --build -d nasne-mcp-http
```

Then register it, for example in Claude Code:

```sh
claude mcp add --transport http nasne http://127.0.0.1:8000/mcp --header "Authorization: Bearer <NASNE_MCP_TOKEN>"
```

Without a token, every process on the same host can use the tools, including the reservation tools when enabled. Use that only behind a proxy in the same host or Pod that authenticates users. The server has no TLS and no OAuth: do not publish its port directly. Requests with an `Origin` header are rejected, so browser-based clients are not supported. See [ADR 0010](docs/adr/0010-mcp-streamable-http.md).

**Verification:** `cargo test -p nasne-mcp` runs a synthetic device, the API, and an MCP client in process, plus binary stdio and HTTP checks. The built API and MCP binaries were run together against `tests/rpc/mock-nasne.mjs`, including a guide read, a reservation, and its cancellation. Real-device behavior remains unverified.

## Device/Storage API

The API requires `NASNE_API_TOKEN` and either `NASNE_DEVICE_ID` with `NASNE_ORIGIN` or `NASNE_DEVICES` (see [Multiple devices](#multiple-devices)) before startup. Device IDs use 1-64 ASCII letters, digits, underscores or hyphens. Origins use the SDK validation below. Tokens use 32-128 ASCII bearer-token characters; generate a random secret as shown above. For mock-only development, run `mise exec -- node tests/rpc/mock-nasne.mjs` in a separate terminal and set both `NASNE_ORIGIN` and `NASNE_MEDIA_ORIGIN` to `http://127.0.0.1:64211`. Startup validates configuration without contacting the device and never prints device origins or tokens. The binary defaults to `127.0.0.1:8080`; `NASNE_API_BIND` accepts an IP address and port to override it, as the Docker image does. It handles Ctrl-C with graceful shutdown. Restart to rotate the token.

Authenticated RPCs use `Authorization: Bearer <token>`. The token grants read access to `DeviceService/ListDevices`, `DeviceService/GetDeviceStatus`, `StorageService/ListStorage`, and `StorageService/GetStorageInfo`. `ListDevices` returns configured IDs even if the device is offline. Obtain HDD IDs from `ListStorage`, then explicitly supply `storage_id` (including zero) to `GetStorageInfo`. The same credential also grants `ProgramService/ListChannels`, `ListRecordings`, `ListReservations`, `GetProgramGuide`, and `SearchPrograms`; see [program limits and protocol evidence](docs/protocol/programs.md). Status reads name and tuning status sequentially; any failure fails the whole RPC. Missing fields remain unknown, raw state codes are preserved, and capacities are provisionally bytes.

Browser consumers can use the exported helper. The local dashboard omits the token argument and uses the server proxy; other clients can supply an in-memory token:

```ts
import { createNasneClient } from "@nasne-kit/api-client";

// Supply a token at runtime. Never place it in a bundle, URL, or VITE_* variable.
const client = createNasneClient(window.location.origin, token);
const { devices } = await client.device.listDevices({});
const deviceId = devices[0].id;
const status = await client.device.getDeviceStatus({ deviceId });
const { storage } = await client.storage.listStorage({ deviceId });
if (storage.length > 0) {
  const info = await client.storage.getStorageInfo({ deviceId, storageId: storage[0].id });
  // uint64 values are bigint; undefined differs from 0n.
  console.log(info.storage?.freeBytes?.toString() ?? "Unknown");
}
```

Use the generated `DeviceServiceClient` and `StorageServiceClient` for Rust, following the transport setup in [the gRPC example](apps/api/examples/grpc.rs) and adding `ClientConfig::with_default_header("authorization", format!("Bearer {token}"))` with a ten-second default timeout. The Web proxies forward only the explicitly allowed RPC paths unchanged.

The server caps inbound bodies at 16 KiB and RPC messages at 4 MiB, names at 1024 UTF-8 bytes, HDD lists at 64 entries, and active hardware RPCs at four per device. RPC deadlines default to thirty seconds and cannot exceed thirty seconds; SDK operations retain five-second deadlines including queue wait, except the binary EPG read, which allows twenty seconds. Reads have no automatic retries. Program guide browsing uses an in-memory stale-while-revalidate cache; other reads remain uncached. Reservation writes keep bounded process-local operation receipts to prevent resending the same operation. Authentication/input failures never initiate device requests. Device failures produce sanitized RPC errors; see [ADR 0002](docs/adr/0002-read-only-api.md) for the mapping and limitations.

### Multiple devices

One API process serves 1-16 devices. Leave `NASNE_DEVICE_ID`, `NASNE_ORIGIN`, `NASNE_MEDIA_ORIGIN`, and `NASNE_SCHEDULE_ORIGIN` empty and set `NASNE_DEVICES` to a JSON array instead, for example in `.env`:

```sh
NASNE_DEVICES='[{"id":"living","origin":"http://HOST1:64210"},{"id":"bedroom","origin":"http://HOST2:64210"}]'
```

Each entry requires `id` (the same 1-64 character rule) and `origin`, and may set `media_origin` and `schedule_origin`; omitted or empty values select the status host on ports 64220 and 64230. IDs must be unique. Setting both `NASNE_DEVICES` and a single-device variable fails at startup. For `dev:local`, export `NASNE_DEVICES` instead of `NASNE_DEVICE_ID`/`NASNE_ORIGIN`.

`ListDevices` returns the IDs in this order. Every other RPC reads only the device named by its `device_id`. Each device has its own request queue, four-request admission budget, and reservation write serialization, so one slow or offline device does not block the others. The read and write tokens apply to every device. Web reads all configured devices and combines Overview, Recordings, Reservations, and Program guide. Devices shows status and storage grouped by device. Guide channels are merged by broadcast/network/transport/service identity, and identical airings (including start time and duration) appear once. Guide details offer a recording-device selector containing writable devices that reported that airing; confirmation names the target device, and cancellation always uses the reservation's source device. A failed device shows a scoped error while successful device data remains visible. Incomplete aggregate totals and capacity stay Unknown. MCP clients can call `list_devices`. See [ADR 0008](docs/adr/0008-multiple-devices.md).

## SDK development

Run the following commands from the repository root. [mise.toml](mise.toml) pins Rust with rustfmt and clippy, plus Python for the scripts and their tests. mise installs rustup automatically if needed; a separate Rust or Python installation is not required. `Cargo.lock` pins dependency resolution. CI installs the same tools from this configuration.

```sh
mise trust
mise install
mise exec -- cargo fmt --all --check
mise exec -- cargo clippy --workspace --all-targets --locked -- -D warnings
mise exec -- cargo test --workspace --all-targets --locked
mise exec -- cargo test --workspace --doc --locked
mise exec -- python3 -m unittest discover -s tests -p 'test_*.py'
```

SDK tests use ephemeral loopback HTTP mocks and synthetic [fixtures](tests/fixtures/status/); API tests use ephemeral loopback gRPC/Connect servers and synthetic device mocks. Browser tests start their own mock and explicitly set synthetic configuration. They never read device configuration or contact actual devices. There are no hardware tests in the suite. The generated RPC documentation includes ignored illustrative snippets; executable RPC tests cover the actual service. CI builds the device inspection example but does not run it.

`mise exec --` selects the pinned tools without requiring shell activation. With [mise activated in your shell](https://mise.jdx.dev/cli/activate.html), you can run `cargo` and `python3` directly inside this repository.

The `nasne-sdk` crate exposes `NasneClient::new("http://HOST:64210")`, then async `get_device_name()`, `get_device_status()`, `list_hdds()`, and `get_storage_info(id)`. Program reads add `list_channels(broadcasting_type)`, `list_recordings(offset, count)`, `list_reservations(offset, count)`, and `get_program_guide(&channels)`. Call these inside a Tokio runtime. The configured HTTP origin must not include credentials, a path, query, or fragment. Include the hardware status port explicitly; standard HTTP port semantics apply if omitted.

The client reuses connections, disables proxies and redirects, serializes requests across clones, limits JSON bodies to 1 MiB (binary EPG has [separate bounds](docs/protocol/programs.md)), and applies a five-second deadline including queue time, except the binary EPG read, which allows twenty seconds. The API and browser allow thirty seconds per RPC; Web proxies allow thirty-two seconds. `with_timeout` overrides all HTTP deadlines, including EPG, with a positive duration of at most 60 seconds. Errors distinguish timeout, transport, HTTP status, device error code, oversized response, and invalid payload, without including private response data or addresses. Unknown state codes are preserved; missing capacities remain `None`.

## Manual contract confirmation

These commands are **for a human reviewer only** and send read-only requests to the explicitly supplied device. They are never invoked by tests or CI. See the [provisional contract and review checklist](docs/protocol/status-storage.md) first.

```sh
# Replace HOST and the disk ID with the authorized review target.
# Capture raw responses privately under the ignored .local/ directory.
mise exec -- python3 scripts/confirm-status-contract.py --confirm-read-only http://HOST:64210 0

# Inspect the same device using SDK parsing; output may contain private names.
mise exec -- cargo run --locked -p nasne-sdk --example inspect -- --confirm-read-only http://HOST:64210

# Time terrestrial guide retrieval with a 30-second per-request deadline.
# Output contains only elapsed times, counts, and sanitized SDK errors.
mise exec -- cargo run --locked -p nasne-sdk --example inspect-guide -- --confirm-read-only http://HOST:64210
```

The capture script requests all four endpoints, including one explicitly selected disk. The SDK `inspect` example requests capacity for each listed disk. Do not publish raw captures or inspection output. The `inspect-guide` example queries terrestrial channels and the stored guide, prints counts and elapsed times even when a read fails, and allows 30 seconds per HTTP request without changing application defaults. Run it from a machine that can reach the device; it bypasses the API, Web, and cluster network path. None of these commands writes device settings or retries failed requests.

## Development approach

- Use English for all repository-authored text, including documentation, code comments, user-facing messages, commit messages, and pull request titles and descriptions.
- Add directories, workspaces, and dependencies as working components become available. Do not publish empty crates or dummy responses for unimplemented features.
- Update the README status, usage instructions, and roadmap as features are implemented. Record reasons for technology changes in the design documents.
- Verify versions against official documentation and actual builds when adopting tools. Pin tool and generator versions, and commit application lockfiles.
- Keep regular tests and CI self-contained with synthetic fixtures and mocks. Distinguish device verification from mock-only checks.
- Do not commit raw device responses, real EPG data, recording history, actual IP addresses or hostnames, or credentials. Keep private investigation data in the ignored `.local/` directory.

## Scope

Start with device status and storage capacity, then add recording and reservation lists, program search, and reservation creation and cancellation. Video playback and downloads, DTCP-IP/DRM circumvention, and recording deletion are outside the initial scope. Automatic recording rules remain a future extension.

## License

[MIT](LICENSE). Check licenses when investigating third-party implementations; do not assume their source code can be reused. nasne-specific terms of use and the scope of manufacturer permission have not been verified.
