# Provisional status and storage contract

Status: **public implementation research and synthetic mock checks only**. No actual device has been contacted. There is no confirmed device model or firmware version. Hardware compatibility, manufacturer permission, and terms of use remain unverified.

## Evidence

Accessed 2026-12-16:

- [nasne_exporter request methods](https://github.com/hatotaka/nasne_exporter/blob/95974fceafcdac46adae2f79b762e7c0c13b4994/pkg/nasneclient/nasuneclient.go) use HTTP GET on port 64210 for the four endpoints below.
- [nasne_exporter response types](https://github.com/hatotaka/nasne_exporter/blob/95974fceafcdac46adae2f79b762e7c0c13b4994/pkg/nasneclient/types.go) identify response members for names, tuning state, HDD lists, and capacity. Go's case-insensitive JSON matching does not establish exact wire capitalization.
- [nasne_exporter capacity collection](https://github.com/hatotaka/nasne_exporter/blob/95974fceafcdac46adae2f79b762e7c0c13b4994/pkg/collector/collector.go) assigns volume sizes directly to byte metrics. This supports, but does not confirm, byte units.
- [node-nasne HDD list requests](https://github.com/naokiy/node-nasne/blob/b25a3acfc6cdea2ba4e45609194c67246c78de29/bin/hdd_list.js), [HDD info requests](https://github.com/naokiy/node-nasne/blob/b25a3acfc6cdea2ba4e45609194c67246c78de29/bin/hdd_info.js), and [capacity aggregation](https://github.com/naokiy/node-nasne/blob/b25a3acfc6cdea2ba4e45609194c67246c78de29/util/hdd_volume_size.js) support the `id` query, uppercase `HDD` member, and camelCase capacity/flag names.

These sources were used as protocol evidence only. The SDK, mocks, and fixtures were written independently; no third-party implementation code was copied.

## Requests and payloads

All requests are GET with no body to a configured HTTP origin (hardware candidate port: 64210). The SDK accepts only this fixed endpoint set and never follows redirects or uses environment proxies. No authentication scheme has been established. Do not expose the device HTTP API publicly.

Every response must be a JSON object with a required integer `errorcode`. The provisional convention is `0` for success; any other integer is returned as a device error before interpreting the payload. Error meanings are unknown. HTTP non-2xx status is an HTTP error even if its body resembles a success payload.

| Path | Query | Success fields used by the SDK |
| --- | --- | --- |
| `/status/boxNameGet` | None | Required string `name` |
| `/status/boxStatusListGet` | None | Optional `tuningStatus`; when present, required integer `status` and optional unsigned `networkId`, `transportStreamId`, `serviceId` |
| `/status/HDDListGet` | None | Required unsigned `number` and `HDD` array; each disk has required unsigned `id` and optional integer `internalFlag`, `mountStatus`, `registerFlag` |
| `/status/HDDInfoGet` | `id=<unsigned 32-bit disk ID>` | Required `HDD` object with matching `id`; optional string `name` and unsigned integer `totalVolumeSize`, `usedVolumeSize`, `freeVolumeSize` |

Wire capitalization, including `errorcode`, `HDD`, and `networkId`, is provisional. The synthetic [fixtures](../../tests/fixtures/status/) define the currently accepted shape; they are invented examples, not captured responses.

Optional missing/null fields become `None`. Unknown members are ignored. Unknown integer state/flag values are retained without claiming idle, recording, mounted, or other meanings. This first SDK does not derive recording status from `tvTimerInfoStatus` or expose unrelated box status members. Required missing/null members, incorrect types, negative capacities, fractional capacities, and integer overflow are rejected. The public model maps volume sizes to optional `u64` byte fields without rounding, conversion, or zero defaults. Used/free values must not individually exceed a known total; equality of their sum to total is not assumed because sampling/reserved-space behavior is unverified.

HDD count must match the list length, and IDs must be unique. Disk IDs are not assumed contiguous or limited to 0/1. There is no automatic fan-out, pagination, or aggregate capacity operation in the SDK; the manual SDK example fetches each listed disk sequentially. Empty disk lists are valid.

Each response is limited to 1 MiB, including chunked bodies. Clones share one in-flight HTTP request slot and a pooled client. The default five-second deadline includes queue time, headers, and body reads; callers can choose a positive deadline up to 60 seconds. No retries are made. Error display/debug output includes neither addresses nor response bodies. Callers must still treat returned device/HDD names and identifiers as private data.

## Mock verification

`crates/nasne-sdk/tests/status.rs` runs an HTTP mock bound exclusively to ephemeral `127.0.0.1` ports. It verifies GET paths and disk query parameters, success decoding, unknown state preservation, optional fields, invalid JSON/types, device errors after HTTP success, HTTP failures, redirect rejection, timeout and connection failures, capacity bounds, disk identity/count checks, and body limits with Content-Length and chunked encoding. Python script tests also use only loopback mocks. Neither suite reads device addresses from the environment or contains hardware tests.

## Human reviewer confirmation

Run only on a device you are authorized to inspect. The agent and CI must not run these commands against hardware. Replace `HOST` yourself; it is deliberately not a discoverable default.

```sh
mise exec -- python3 scripts/confirm-status-contract.py --confirm-read-only http://HOST:64210 0
mise exec -- cargo run --locked -p nasne-sdk --example inspect -- --confirm-read-only http://HOST:64210
```

The Python script uses only the standard library (Python 3.10+). It captures exact response bodies for all four endpoints under a fresh private directory in ignored `.local/`, disables proxies/redirects, uses a five-second socket timeout and a 1 MiB response limit, and never retries. The supplied ID selects a single disk for `HDDInfoGet`. Nonzero device error responses are retained for review. On HTTP, JSON, or transport failure it stops, leaving any partial capture private. The SDK example displays typed results and queries every listed disk. Its output may include private names; keep it local as well.

Record only sanitized conclusions here after review:

- Device model, firmware version, and verification date.
- HTTP status, exact field spelling/types, success `errorcode`, and behavior for an unavailable disk ID using these read-only requests.
- Whether list count matches length; which disk IDs actually occur; missing/null behavior for disconnected/unmounted storage.
- Whether capacities are integer bytes. Compare with the device UI while accounting for GB/GiB display differences and reserved capacity; do not infer units solely from plausibility.
- Status/flag meanings observed in known conditions; retain unknowns when evidence is insufficient.
- Whether raw captures and SDK parsing agree. If not, update the documented contract and synthetic fixtures without committing actual responses.

Do not publish captures, actual hostnames/IP addresses, serial numbers, program data, or raw SDK output. Do not expand this verification into device writes or network discovery.
