# nasne API investigation notes

This page tracks investigation. **No endpoints have been verified on a device.** The [status/storage contract](status-storage.md) records public implementation evidence, synthetic mock checks, and manual reviewer commands for the four SDK endpoints. The [program browsing contract](programs.md) adds public evidence and synthetic verification for channels, recordings, reservations, and binary EPG. The [reservation write contract](reservation-writes.md) records the selected SOAP flow; the JSON conflict/write endpoints below remain unimplemented candidates. Do not infer HTTP methods, query/body formats, responses, or error codes without evidence.

## Candidates

| Candidate port | Candidate path | Purpose | Phase |
| --- | --- | --- | --- |
| 64210 | `/status/boxNameGet`, `/status/boxStatusListGet` | Device name and status | Phase 1 |
| 64210 | `/status/HDDListGet`, `/status/HDDInfoGet?id=0` | HDD list and capacity | Phase 1 |
| 64210 | `/status/channelListGet` | Channels | Phase 2 |
| 64220 | `/recorded/titleListGet` | Recordings | Phase 2 |
| 64220 | `/schedule/reservedListGet` | Reservations | Phase 2 |
| 64220 | `/schedule/conflictListGet` | Conflicts; meaning and availability need verification | Phase 2 |
| 64220 | `/schedule/reservedInfoCreate`, `/schedule/reservedInfoDelete` | Reservation creation and cancellation | Phase 3; device writes require permission |

Program guide retrieval is implemented using the separate binary flow documented in [programs.md](programs.md). Device-side search and recording-failure retrieval remain unimplemented. External RPC service names do not necessarily correspond to nasne endpoints.

## What to record

Add notes for each feature in this directory, including:

- Source URLs and access dates. Distinguish public implementation research, synthetic mock checks, and device observations.
- Observed device model, firmware, and verification date. State explicitly when device behavior is unverified.
- HTTP method, port, path, query/body, response structure, units, time formats, and pagination.
- Device error meanings, including errors after HTTP success; missing/unknown values, model differences, and timeout handling.
- Paths to synthetic fixtures and corresponding tests, plus remaining unknowns.

Do not scan the network without connection information. Investigate only devices authorized by their owners, and obtain explicit permission for write tests. Publish synthetic examples only; never commit raw responses, recording history, real EPG data, or connection details.

## References

These investigation sources came from the handoff document. Specific files reviewed for the SDK are pinned in the [status/storage notes](status-storage.md). No third-party implementation code was copied. The remaining references have not been verified; do not assume source code can be copied.

- [node-nasne](https://github.com/naokiy/node-nasne)
- [nasne-wrapper](https://github.com/mtane0412/nasne-wrapper)
- [nasne_exporter](https://github.com/hatotaka/nasne_exporter)
- [nasne exporter article](https://qiita.com/hatotaka/items/87293490643e90f61852)
