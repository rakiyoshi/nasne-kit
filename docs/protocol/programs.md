# Read-only program browsing contract

This is a provisional implementation based on public protocol evidence, reviewed on 2026-12-18. **The full contract and firmware compatibility remain unverified on hardware.** Synthetic tests confirm our parser and application flow. A limited read-only display diagnostic confirmed a legacy caption mark (`U+E0FE`) in device-returned title text; no titles or raw responses were retained. No third-party implementation source was copied. Keep real schedules, recording history, MAC addresses, captures, and connection details private under `.local/`.

## Evidence

- [node-nasne channel list](https://github.com/naokiy/node-nasne/blob/b25a3acfc6cdea2ba4e45609194c67246c78de29/bin/channel_list.js) and [reservation list](https://github.com/naokiy/node-nasne/blob/b25a3acfc6cdea2ba4e45609194c67246c78de29/bin/reserved_list.js): status channel endpoint, broadcasting types, and reservation query parameters.
- [nasne_exporter models](https://github.com/hatotaka/nasne_exporter/blob/95974fceafcdac46adae2f79b762e7c0c13b4994/pkg/nasneclient/types.go): recording list counts, string identifiers, timestamps, durations, and channel fields.
- [nasne-checker client](https://github.com/abcang/nasne-checker/blob/e2be7ac405bda69647fd33932934d5e13bd96faf/src/nasne.ts): media port, reservation fields, genre structure, and raw conflict IDs.
- TorneMobileHomeBrew: [endpoints](https://github.com/mar1mo-41414/TorneMobileHomeBrew/blob/ff98666a943d05b4fe4354174f300fdfc1c8ae4c/lib/core/endpoints.dart), [EPG service](https://github.com/mar1mo-41414/TorneMobileHomeBrew/blob/ff98666a943d05b4fe4354174f300fdfc1c8ae4c/lib/core/services/epg.dart), [EPG parser](https://github.com/mar1mo-41414/TorneMobileHomeBrew/blob/ff98666a943d05b4fe4354174f300fdfc1c8ae4c/lib/core/parsing/epg.dart), and [capture notes](https://github.com/mar1mo-41414/TorneMobileHomeBrew/blob/ff98666a943d05b4fe4354174f300fdfc1c8ae4c/tool/epg_capture/README.md): binary request/response format, token, EIT sections, and text encoding.

## JSON reads

| Method / default port | Path | Response used |
| --- | --- | --- |
| GET / 64210 | `/status/channelListGet?broadcastingType=2` | `channel` array; network/transport/service IDs, service name/type and channel number; optional `number` |
| GET / 64220 | `/recorded/titleListGet` | `totalMatches`, `numberReturned`, `item` |
| GET / 64220 | `/schedule/reservedListGet` | Same page structure; optional raw `conflictId` |

Broadcasting types are 2 terrestrial, 3 BS, 4 CS. Page requests send `searchCriteria=0`, `filter=0`, `sortCriteria=0`, zero-based `startingIndex`, `requestedCount`, `withDescriptionLong=1`, and `withUserData=0`. No title sort meaning is inferred. Empty lists may omit `item`; inconsistent counts, duplicate IDs, and non-progress pages fail. SDK pages require 1–64 items, with offsets and totals limited to 1,000,000. Channel lists are limited to 256 unique service triples.

IDs remain opaque strings. Optional fields stay absent; zero duration and zero raw codes stay zero. Compact `YYYYMMDDHHMMSS` timestamps mean JST; RFC 3339 offsets are preserved as absolute Unix seconds. Invalid dates fail. Titles/channel names are limited to 1,024 UTF-8 bytes, descriptions to 16,384 bytes, and genre lists to 16 entries. JSON responses require integer `errorcode=0` and are limited to 1 MiB. Genre/conflict codes are exposed without guessing their meanings.

`NASNE_ORIGIN` supplies the status origin. Media reads default to its host on port 64220; optional `NASNE_MEDIA_ORIGIN` supports proxies and synthetic tests. Both use existing origin validation, no redirects/proxies/retries, one shared in-flight HTTP request, and a five-second request deadline including queueing and body reads.

Web interprets reservation `eventId=65536` as "Target program not found" and positive `conflictId` as "Reservation conflict", retaining the code. These warnings follow [nasne-checker's 2016 device observations](https://abcang.hatenablog.com/entry/2016/09/02/000137), not a manufacturer contract. Missing, zero, or negative conflict values do not trigger this warning. Current hardware/firmware behavior and correspondence with official app warnings remain unverified; no conflict priority or recording outcome is inferred.

## Binary EPG read

1. GET `/status/EPGVersionInfoGet?broadcastingType=N` on the status origin. The version table has a 12-byte header, a big-endian record count at offset 8, then service triples and flags. Basic/extended version blocks each add 68 bytes to the 8-byte record; CS adds a four-byte trailer. Unknown flags and truncated records fail.
2. Match known channels, excluding service type 192. Build an eight-byte request header plus 24 bytes per service: service triple, two padding bytes, and two eight-byte section masks. Basic/extended masks follow available sides; the CS flag requests extended data too.
3. GET `/status/networkIfInfoGet`; derive the PIN from the last three MAC octets with separators removed, preserving case. Compute `base64(SHA1(PIN || "/chEpg/EPGGet" || first 256 request bytes))`. This SHA-1 use is the device protocol, not application authentication. Neither MAC, PIN, token, nor raw body is logged or returned by the API.
4. POST `/chEpg/EPGGet` on the status origin with `Content-Type: application/binary` and `X-DTVToken`. **This POST reads stored guide data and changes no reservation or setting.** XOR the response with `0x9d`, then inflate zlib.
5. Scan for known-service EIT sections, check CRC32/MPEG-2, parse MJD/BCD start times as JST and BCD durations as seconds, and merge repeated basic/extended events by service triple, event ID, and start time. Short/extended/content descriptors supply title, description, and genre. Unknown time/duration remain absent. Decode ARIB STD-B24 text with `arib` 0.3.0's text-only feature; unmapped DRCS characters become replacements. Extended item `番組名` is a fallback title.

Version responses are limited to 128 KiB, compressed EPG to 8 MiB, inflated data to 16 MiB, and events to 32,768. Invalid checksums, malformed fields, trailing compressed data, excessive inflation, and oversized normalized fields fail without exposing the payload. The binary EPG POST allows twenty seconds including queueing and body reads; other device requests retain five-second deadlines. Explicit SDK `with_timeout` settings override both. API/browser RPCs allow thirty seconds and Web proxies allow thirty-two seconds. API reads share existing authentication and admission controls. The SDK does not cache EPG data. API browsing retains up to three full snapshots per device in memory for 24 hours, serving cached reads while revalidating in the background; expired reads wait for a new fetch. Successful revalidation updates the cache, failures preserve unexpired data, and concurrent refreshes for a key are deduplicated. Guide fetches of one device run one at a time. Keyword search reads the same snapshots and revalidates those older than ten minutes; it sends no search request to the device (see [ADR 0012](../adr/0012-program-search.md)). Reservation preflight bypasses this cache. No EPG data is written to disk.

## Web text presentation

Device JSON may contain legacy ARIB private-use program marks. The [Unicode Japanese TV Symbols evidence](https://www.unicode.org/L2/L2007/07259-japanese-tv.pdf), pages 4–5, identifies `U+E0FE` as the caption mark. Web hides caption-availability marks by request (legacy `U+E0FE`, Unicode `U+1F211`, and literal `[字]`). Other known program marks use bracketed text such as `[新]` and `[再]`, avoiding a custom font. The shared formatter applies to titles, channel names, descriptions, accessible names, and loaded-data search. API search compares Unicode squared marks as the same bracketed text; legacy private-use marks are compared unchanged. Ordinary text and unmapped symbols remain unchanged; the SDK/API retain the original metadata.

## Verification and open work

`tests/rpc/program-fixtures.mjs` independently generates synthetic CRC-valid EIT sections, version tables, token checks, and eight days of schedules. `tests/fixtures/programs/` contains synthetic list pages and binary parser fixtures. SDK tests cover timestamp offsets, missing/zero fields, opaque large IDs, bounds, counts, invalid JSON structures, malformed binary data, CRC, unknown times, and decompression limits. API and Chromium tests exercise authenticated read flows, validation, paging, details, filters, failure recovery, and all three Web server modes. Regular tests contact loopback mocks only.

Before claiming device support, confirm model/firmware, media queries and counts, compact timestamp interpretation, empty guide behavior, version flags/headers, MAC case/token, Japanese titles and descriptors, and large schedules against an authorized device. Empty binary responses or unsupported variants currently produce sanitized read errors. Genre/conflict meanings and device-side search remain unverified. Playback, thumbnails, recording deletion, reservation creation/cancellation, and network discovery are not implemented.
