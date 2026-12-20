# ADR 0005: Read-only program browsing

Status: implemented with synthetic verification; device compatibility unverified.

## Context and decision

The approved blue prototype includes Overview, Recordings, Program guide, Reservations, and Devices. Implement these as API-backed read-only views using the existing native DOM/TypeScript, Connect client, thin Bun Web server, and separate Rust API container. Reservation creation and cancellation are deferred by request. Do not ship sample programs, marketing copy, thumbnails, or nonfunctional write/playback controls.

Add ProgramService with `ListChannels`, `ListRecordings`, `ListReservations`, and `GetProgramGuide`. Generate both language clients from Protobuf. Reuse configured device resolution, server-held credentials, the explicit Web read allowlist, and shared SDK admission/deadlines. The SDK handles JSON pages on port 64220 and binary EPG on port 64210; protocol evidence and limits are recorded in [programs.md](../protocol/programs.md). The API still serves no frontend assets. MCP remains a future independent container.

## Behavior and limits

- Overview displays device/storage and the first four recordings/reservations with device-reported totals. A warning panel above the totals lists reservations with `eventId=65536` (target program not found) or `conflictId>0` (reservation conflict, preserving the raw code). It checks up to 16 reservation pages of 64 items per refresh, shows incomplete checks on failures or the page limit, and hides the panel only after a complete check finds no warnings. Missing capacity remains unknown. Devices retains exact byte capacities and raw status codes.
- Recording and reservation pages request 32 items, with Previous/Next controls. Recording title/channel/description search and raw genre filtering apply only to the loaded page. Details use native modal dialogs, safe text nodes, and string IDs. Reservation rows and details show the same warnings as Overview. Warning interpretations follow public observations and remain unverified on hardware; they do not predict recording success or infer conflict priority.
- Guide selection uses terrestrial/BS/CS, a JST date, and four-hour intervals. The API accepts half-open intervals up to 24 hours and returns at most 256 overlapping programs plus a truncation flag. The timeline clips to actual start/duration, separates overlaps into lanes, and scrolls horizontally on small screens. Unknown times/durations are listed separately. Guide search filters loaded title/channel text.
- Web hides caption-availability marks by request and renders other known ARIB program marks as bracketed text, including in details, accessible names, and search. API metadata stays unchanged.
- Refresh and navigation clear stale data and cancel previous browser reads. There is no polling, automatic retry, database, image retrieval, or device-side search. Dates are always displayed in JST. The API response ceiling is 4 MiB; inbound requests remain limited to 16 KiB.

The API keeps one full guide snapshot per configured device and broadcast band in memory for up to 24 hours after its last successful fetch. Cached reads return immediately and start one background revalidation per key; overlapping reads reuse the existing refresh. Successful fetches replace the snapshot, while failures retain it until expiry. Initial or expired reads wait for a successful fetch, and simultaneous cold reads share it. Date/window filtering and the 256-program limit apply after cache lookup. Snapshots disappear on restart, have no disk persistence, and use the SDK response/event bounds. Refresh uses the same cache policy; background changes appear on the next guide read. Reservation preflight still reads the device directly.

Standard/platform facilities handle dates, dialogs, DOM text, and layout. New SDK dependencies are restricted to ARIB text decoding (`arib`, MIT, text feature only), zlib (`flate2`), validated timestamps (`chrono`, no clock feature), and the protocol's SHA-1/base64 token (`sha1`, `base64`). Reimplementing those formats would add risky parser code. Existing dependencies handle HTTP and JSON.

## Verification

Synthetic SDK/API tests cover pages, IDs beyond JavaScript integer precision, optional/zero values, JST conversion, malformed payloads, EPG checksums and decompression bounds, authorization, and unsupported writes. Browser tests cover all five views, paging/filtering/details, responsive widths down to 320px, sanitized errors, recovery, and development/preview/Bun servers. Real hardware, Japanese firmware variants, and production deployment remain unverified. The original HTML prototype remains a separate design reference.

Separate Web/API images build and start under Docker Desktop with both `up --build -d` and `up -d`. An isolated Compose project uses synthetic device data and ports 15173/18080, separately from the normal listeners. Four Chromium cases pass against the containers for overview/reservation details, recording search/filtering/pagination, binary guide browsing, and error recovery, including after recreating containers without rebuilding. Smoke checks pass for static assets, non-root Web execution, RPC forwarding, authentication, and rejected requests. Test containers are removed afterward. Real-device compatibility remains unverified.
