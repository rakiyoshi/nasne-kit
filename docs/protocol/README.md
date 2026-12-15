# nasne API investigation notes

This page is a starting point for investigation. **The following endpoints are candidates from the handoff document; their existence and behavior have not been verified on a device.** Do not infer HTTP methods, query/body formats, responses, or error codes without evidence.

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

Program guide, search, and recording-failure retrieval have not been investigated. External RPC service names do not necessarily correspond to nasne endpoints.

## What to record

Add notes for each feature in this directory, including:

- Source URLs and access dates. Distinguish public implementation research, synthetic mock checks, and device observations.
- Observed device model, firmware, and verification date. State explicitly when device behavior is unverified.
- HTTP method, port, path, query/body, response structure, units, time formats, and pagination.
- Device error meanings, including errors after HTTP success; missing/unknown values, model differences, and timeout handling.
- Paths to synthetic fixtures and corresponding tests, plus remaining unknowns.

Do not scan the network without connection information. Investigate only devices authorized by their owners, and obtain explicit permission for write tests. Publish synthetic examples only; never commit raw responses, recording history, real EPG data, or connection details.

## References

These investigation sources came from the handoff document. Their content, behavior, and licenses were not checked during this setup. Verify them before use; do not assume source code can be copied.

- [node-nasne](https://github.com/naokiy/node-nasne)
- [nasne-wrapper](https://github.com/mtane0412/nasne-wrapper)
- [nasne_exporter](https://github.com/hatotaka/nasne_exporter)
- [nasne exporter article](https://qiita.com/hatotaka/items/87293490643e90f61852)
