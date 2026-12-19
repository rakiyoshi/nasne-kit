# ADR 0008: Multiple configured devices

Status: accepted, 2026-12-19. Verified with synthetic mocks, loopback API/MCP tests, and Chromium. No real device was contacted.

## Context

Every Device/Storage/Program/Reservation RPC already takes a `device_id`, and `ListDevices` returns a list, but the API accepted only one configured device ([ADR 0002](0002-read-only-api.md)). Households with more than one nasne had to run one API per device. Web always used the first listed device, and MCP required `device_id` only when the API listed several.

## Decision

The API serves 1-16 configured devices from one process. The public contract is unchanged: no Protobuf field, RPC, or error code is added.

- `ListDevices` returns every configured ID in configuration order, without contacting hardware.
- Each request resolves its `device_id` against the configured list. Invalid IDs still return `InvalidArgument` and unknown IDs `NotFound`, before any device request. No request can supply an origin.
- Each device has its own SDK client (and so its own serialized HTTP queue), its own four-request read admission budget, and its own reservation write state. A stalled, saturated, or unreachable device therefore cannot block reads of another device. Reservation writes are serialized per device, and operation receipts are kept per device (up to 4,096 each).
- The read token and the optional write token apply to every configured device. Per-device credentials or per-device write enablement are not provided; run separate APIs if devices need different access.
- There is still no aggregation across devices: each RPC reads exactly one device, so partial-failure policy stays with the consumer.

### Configuration

The existing single-device variables keep working unchanged. For several devices, set `NASNE_DEVICES` to a JSON array:

```sh
NASNE_DEVICES='[{"id":"living","origin":"http://HOST1:64210"},{"id":"bedroom","origin":"http://HOST2:64210","media_origin":"http://HOST2:64220","schedule_origin":"http://HOST2:64230"}]'
```

Each object requires `id` and `origin` and may set `media_origin` and `schedule_origin` (empty means the default port on the status host). Unknown fields, duplicate IDs, an empty list, and more than 16 devices are rejected at startup. `NASNE_DEVICES` cannot be combined with `NASNE_DEVICE_ID`, `NASNE_ORIGIN`, `NASNE_MEDIA_ORIGIN`, or `NASNE_SCHEDULE_ORIGIN`; an ambiguous configuration fails instead of silently preferring one source. Errors are fixed messages that never echo IDs, origins, or tokens.

JSON in one variable fits Compose and `.env` files without a per-device variable naming scheme (device IDs may contain hyphens, which are awkward in variable names) and without adding a configuration file. `serde`/`serde_json` were already in the lockfile through the SDK.

### Consumers

- **Web** adds a device selector to the header. It is hidden while only one device is configured. The selection is saved in browser storage and falls back to the first device when the saved ID is no longer configured. Changing devices resets pagination, closes open dialogs, and reloads the current view. The selector is disabled while a reservation write is in progress. The Web proxy is unchanged: it never learns device origins.
- **MCP** adds a read-only `list_devices` tool that returns configured IDs. `get_device_status` and `get_storage_info` still accept an optional `device_id`; when it is omitted and several devices are configured, the error points to `list_devices`.

## Verification

- API tests run two or three devices against separate loopback mocks: listing order, routing of each ID to only its own mock, `NotFound`/`InvalidArgument` without device requests, per-device admission (one device saturated while another answers and a closed port maps to `Unavailable`), device-list validation, JSON parsing without echoing values, and binary startup failures for ambiguous or invalid lists.
- MCP tests list two devices through the real API, require `device_id` for the read tools, and read the selected device.
- Chromium (`bun run test:multi-device`) runs the API with a synthetic device and a closed port: the selector lists both, switching reads only the selected device, the choice survives a reload, and a removed saved ID falls back to the first device. The existing single-device suite checks that the selector stays hidden.

These checks do not establish hardware compatibility or behavior with several real devices on one network.
