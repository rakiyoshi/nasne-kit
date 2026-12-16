# nasne-kit

A collection of tools built on an independent SDK for nasne's LAN HTTP API, for use by AI clients, web browsers, external programs, and monitoring systems. This is an unofficial project with no manufacturer affiliation.

The goal is to inspect device status, storage, channels, programs, recordings, and reservations, then support program search and reservation creation and cancellation. The project targets personal homelab use without requiring any particular infrastructure.

## Current status

**Phase 0 RPC connectivity and the read-only SDK are implemented.** A minimal `connectrpc` server accepts the generated Rust gRPC client and the browser Connect-ES client using the same proto. The SDK retrieves device name, tuning status, HDD lists, and per-disk capacity from synthetic loopback mocks. Real-device compatibility remains unverified. Device/Storage RPCs, MCP, the device Web UI, and Exporter remain planned.

The first milestone is a read-only system that retrieves device status and HDD capacity from a mock with synthetic data and exposes them through the API, MCP, Web, and Exporter.

## Where to start

1. Read the [architecture and decisions](docs/architecture.md) for component responsibilities and dependency direction.
2. Start with Phase 0 in the [roadmap](docs/roadmap.md). Use its tasks and acceptance criteria to track progress.
3. Record evidence and verification results in the [protocol investigation notes](docs/protocol/README.md) when implementing nasne communication.

The SDK can be developed independently of the application API and does not depend on RPC types or frameworks. The next integration work is Phase 1 Device/Storage RPCs and consumers.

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
mise exec -- cargo run --locked -p nasne-api
mise exec -- bun run dev
```

Open [http://127.0.0.1:5173](http://127.0.0.1:5173), enter text, and press **Send**. The page displays the echoed text or an RPC error. The Vite development proxy forwards the same-origin RPC path to `127.0.0.1:8080`; it does not translate protocols. A generated Rust client calls the API directly over gRPC/HTTP/2:

```sh
mise exec -- cargo run --locked -p nasne-api --example grpc
```

Expected output: `Hello from Rust gRPC`. Both servers bind only to loopback. This proof of concept echoes up to 1024 UTF-8 bytes, accepts empty text, and accesses no device. It has no authentication, TLS, or production static-file hosting. See [ADR 0001](docs/adr/0001-rpc-connectivity.md) for the decision, verified paths, and limitations.

Run the browser checks after installing Chromium (on Linux, use `install --with-deps chromium` if system libraries are missing). Stop manually started development servers first; tests start and stop their own servers on ports 8080 and 5173:

```sh
mise exec -- bun x playwright install chromium
mise exec -- bun run test:rpc
```

CI runs the Rust/Python checks below plus Buf lint, generated-code drift checks, TypeScript typecheck/build, and Chromium RPC tests. `buf breaking` compares against the PR base or previous push when that commit contains `buf.yaml`; the initial schema establishes the first baseline.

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

SDK tests use ephemeral loopback HTTP mocks and synthetic [fixtures](tests/fixtures/status/); API tests use an ephemeral loopback gRPC server. They never read device configuration or contact actual devices. There are no hardware tests in the suite. The generated RPC documentation includes ignored illustrative snippets; executable RPC tests cover the actual service. CI builds the device inspection example but does not run it.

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
