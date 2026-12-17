# nasne-kit

A collection of tools built on an independent SDK for nasne's LAN HTTP API, for use by AI clients, web browsers, external programs, and monitoring systems. This is an unofficial project with no manufacturer affiliation.

The goal is to inspect device status, storage, channels, programs, recordings, and reservations, then support program search and reservation creation and cancellation. The project targets personal homelab use without requiring any particular infrastructure.

## Current status

**The read-only SDK and Device/Storage API are implemented with synthetic mock verification.** `nasne-api` exposes configured device IDs, live name/status, HDD lists, and per-disk capacity over native gRPC and browser Connect, with shared-token read access. Rust and Chromium clients use the same generated proto contract. Real-device compatibility remains unverified. MCP, the device Web UI, and Exporter remain planned.

The first milestone is a read-only system that retrieves device status and HDD capacity from a mock with synthetic data and exposes them through the API, MCP, Web, and Exporter.

## Where to start

1. Read the [architecture and decisions](docs/architecture.md) for component responsibilities and dependency direction.
2. Start with Phase 0 in the [roadmap](docs/roadmap.md). Use its tasks and acceptance criteria to track progress.
3. Record evidence and verification results in the [protocol investigation notes](docs/protocol/README.md) when implementing nasne communication.

The SDK can be developed independently of the application API and does not depend on RPC types or frameworks. The next integration work is Phase 1 MCP, device Web UI, and Exporter consumers. See the [API design](docs/adr/0002-read-only-api.md) for its contract and failure semantics.

## RPC development

Install [mise](https://mise.jdx.dev/getting-started.html), then run from the repository root:

```sh
mise trust
mise install
mise exec -- bun install --frozen-lockfile
mise exec -- bun run lint:proto
mise exec -- bun run generate
mise exec -- bun run check:generated
mise exec -- bun run typecheck
mise exec -- bun run build
```

`mise.toml` pins Rust, Python, Bun, and Node (used by the TypeScript tools). `Cargo.lock` and `bun.lock` pin dependency resolution. Buf CLI and Protobuf-ES are exact development dependencies; `buf.gen.yaml` pins remote Rust plugins and their revisions. Generation needs network access to the Buf Schema Registry, but no `protoc` installation or Buf account. All generated Rust/TypeScript files are committed and must not be edited manually. Regular Cargo and Web builds use those files without running generators. Drift checks regenerate into a temporary directory and detect changed, missing, and extra files without modifying the checkout.

Start the API in one terminal and the browser development server in another:

```sh
# Set these only in the API terminal; use an authorized device or local mock origin.
export NASNE_DEVICE_ID=primary
export NASNE_ORIGIN=http://HOST:64210
export NASNE_API_TOKEN="$(openssl rand -hex 32)"
mise exec -- cargo run --locked -p nasne-api

# In another terminal:
mise exec -- bun run dev
```

Open [http://127.0.0.1:5173](http://127.0.0.1:5173), enter text, and press **Send**. The page displays the echoed text or an RPC error. The Vite development proxy forwards the same-origin RPC path to `127.0.0.1:8080`; it does not translate protocols. A generated Rust client calls the API directly over gRPC/HTTP/2:

```sh
mise exec -- cargo run --locked -p nasne-api --example grpc
```

Expected output: `Hello from Rust gRPC`. Both servers bind only to loopback. The public Echo probe accepts up to 1024 UTF-8 bytes, including empty text, and accesses no device. Device/Storage RPCs require the configured bearer token. There is no TLS or production static-file hosting; do not forward this listener for external access. See [ADR 0001](docs/adr/0001-rpc-connectivity.md) for transport decisions and [ADR 0002](docs/adr/0002-read-only-api.md) for the API contract.

Run the browser checks after installing Chromium (on Linux, use `install --with-deps chromium` if system libraries are missing). Stop manually started development servers first; tests start and stop their own servers on ports 8080, 5173, and the synthetic device port 64211:

```sh
mise exec -- bun x playwright install chromium
mise exec -- bun run test:rpc
```

CI runs the Rust/Python checks below plus Buf lint, generated-code drift checks, TypeScript typecheck/build, and Chromium RPC tests. `buf breaking` compares against the PR base or previous push when that commit contains `buf.yaml`; the initial schema establishes the first baseline.

## Run the API with Docker

Install Docker with the Compose plugin, then prepare local configuration:

```sh
cp .env.example .env
openssl rand -hex 32
```

Edit `.env`: replace `HOST` with the authorized device's LAN address and paste the generated token into `NASNE_API_TOKEN`. The device must be reachable from the container; `127.0.0.1` refers to the container itself. `.env` is ignored by Git and excluded from the Docker build context.

```sh
docker compose up --build -d
docker compose logs -f nasne-api
# Stop and remove the container:
docker compose down
```

The API is available at `http://127.0.0.1:8080` over Connect and gRPC. Check the public Echo probe without contacting hardware:

```sh
curl --fail-with-body http://127.0.0.1:8080/nasne.v1.ConnectivityService/Echo \
  -H 'Content-Type: application/json' \
  -H 'Connect-Protocol-Version: 1' \
  -d '{"text":"Hello from Docker"}'
```

Expected response: `{"text":"Hello from Docker"}`. Device/Storage calls still require the configured bearer token. Compose requires all three configuration values and reads them from `.env` or the shell. Stop any native API process using port 8080 first.

To use Docker directly with the same `.env`:

```sh
docker build -t nasne-api .
docker run --rm --env-file .env -p 127.0.0.1:8080:8080 nasne-api
```

The image uses a [multi-stage Rust build](https://hub.docker.com/_/rust), the Rust version pinned in `mise.toml`, and `Cargo.lock`; it needs no host Rust installation or code generation. It runs the binary as a non-root user and uses SIGINT for graceful shutdown on `docker stop`. Inside the container, `NASNE_API_BIND=0.0.0.0:8080` allows Docker's port forwarding; Compose publishes only on the host's loopback interface. Keep this local-only setup private; remote access requires TLS and a separate access-control design.

## Device/Storage API

The API requires `NASNE_DEVICE_ID`, `NASNE_ORIGIN`, and `NASNE_API_TOKEN` before startup. Device IDs use 1-64 ASCII letters, digits, underscores or hyphens. Origins use the SDK validation below. Tokens use 32-128 ASCII bearer-token characters; generate a random secret as shown above. For mock-only development, run `mise exec -- node tests/rpc/mock-nasne.mjs` in a separate terminal and set `NASNE_ORIGIN=http://127.0.0.1:64211`. Startup validates configuration without contacting the device and never prints device origins or tokens. The binary defaults to `127.0.0.1:8080`; `NASNE_API_BIND` accepts an IP address and port to override it, as the Docker image does. It handles Ctrl-C with graceful shutdown. Restart to rotate the token.

Authenticated RPCs use `Authorization: Bearer <token>`. The token grants read access to `DeviceService/ListDevices`, `DeviceService/GetDeviceStatus`, `StorageService/ListStorage`, and `StorageService/GetStorageInfo`. `ListDevices` returns configured IDs even if the device is offline. Obtain HDD IDs from `ListStorage`, then explicitly supply `storage_id` (including zero) to `GetStorageInfo`. Status reads name and tuning status sequentially; any failure fails the whole RPC. Missing fields remain unknown, raw state codes are preserved, and capacities are provisionally bytes.

Browser consumers can use the exported helper; the existing page remains the Echo demo:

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

Use the generated `DeviceServiceClient` and `StorageServiceClient` for Rust, following the transport setup in [the gRPC example](apps/api/examples/grpc.rs) and adding `ClientConfig::with_default_header("authorization", format!("Bearer {token}"))` with a ten-second default timeout. The Vite development proxy forwards all `/nasne.v1.*` service paths unchanged.

The server caps inbound bodies/messages at 16 KiB, names at 1024 UTF-8 bytes, HDD lists at 64 entries, and active hardware RPCs at four. Deadlines default to and cannot exceed ten seconds; SDK operations retain five-second deadlines including queue wait. There are no automatic retries or cached successes. Authentication/input failures never initiate device requests. Device failures produce sanitized RPC errors; see [ADR 0002](docs/adr/0002-read-only-api.md) for the mapping and limitations.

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

The `nasne-sdk` crate exposes `NasneClient::new("http://HOST:64210")`, then async `get_device_name()`, `get_device_status()`, `list_hdds()`, and `get_storage_info(id)`. Call these inside a Tokio runtime. The configured HTTP origin must not include credentials, a path, query, or fragment. Include the hardware status port explicitly; standard HTTP port semantics apply if omitted.

The client reuses connections, disables proxies and redirects, serializes requests across clones, limits each body to 1 MiB, and applies a five-second deadline including queue time. `with_timeout` accepts a positive deadline of at most 60 seconds. Errors distinguish timeout, transport, HTTP status, device error code, oversized response, and invalid payload, without including private response data or addresses. Unknown state codes are preserved; missing capacities remain `None`.

## Manual contract confirmation

These commands are **for a human reviewer only** and send read-only requests to the explicitly supplied device. They are never invoked by tests or CI. See the [provisional contract and review checklist](docs/protocol/status-storage.md) first.

```sh
# Replace HOST and the disk ID with the authorized review target.
# Capture raw responses privately under the ignored .local/ directory.
mise exec -- python3 scripts/confirm-status-contract.py --confirm-read-only http://HOST:64210 0

# Inspect the same device using SDK parsing; output may contain private names.
mise exec -- cargo run --locked -p nasne-sdk --example inspect -- --confirm-read-only http://HOST:64210
```

The capture script requests all four endpoints, including one explicitly selected disk. The SDK example requests capacity for each listed disk. Do not publish raw captures or inspection output. Neither command writes device settings or retries failed requests.

## Development approach

- Use English for all repository-authored text, including documentation, code comments, user-facing messages, commit messages, and pull request titles and descriptions.
- Add directories, workspaces, and dependencies as working components become available. Do not publish empty crates or dummy responses for unimplemented features.
- Update the README status, usage instructions, and roadmap as features are implemented. Record reasons for technology changes in the design documents.
- Verify versions against official documentation and actual builds when adopting tools. Pin tool and generator versions, and commit application lockfiles.
- Keep regular tests and CI self-contained with synthetic fixtures and mocks. Distinguish device verification from mock-only checks.
- Do not commit raw device responses, real EPG data, recording history, actual IP addresses or hostnames, or credentials. Keep private investigation data in the ignored `.local/` directory.

## Scope

Start with device status and storage capacity, then add recording and reservation lists, program search, and reservation creation and cancellation. Video playback and downloads, DTCP-IP/DRM circumvention, and recording deletion are outside the initial scope. Automatic recording rules and multiple-device support are future extensions.

## License

[MIT](LICENSE). Check licenses when investigating third-party implementations; do not assume their source code can be reused. nasne-specific terms of use and the scope of manufacturer permission have not been verified.
