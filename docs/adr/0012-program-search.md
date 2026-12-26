# ADR 0012: Program search across the whole guide

Status: accepted, 2026-12-26. Verified with synthetic mocks only. No real device was contacted.

## Context

Guide reads return one broadcast band, at most 24 hours, and at most 256 programs. Finding a program without knowing its channel and day took dozens of calls through MCP, and Web could only filter the loaded day. The API already keeps full guide snapshots per device and band ([ADR 0005](0005-program-browsing.md)). Whether and how a device can search its own guide is unverified.

## Decision

Add `ProgramService/SearchPrograms`, a read of one device that searches the API's guide snapshots. MCP exposes it as `search_programs`, and Web as a search form in Program guide.

- **Matching.** A query holds 1-16 keywords separated by whitespace, including U+3000, in at most 512 UTF-8 bytes. Every keyword must occur in the title or in the description. Both sides are compared after Unicode NFKC and lowercasing, so full-width/half-width forms, half-width katakana with voicing marks, and letter case are equal. NFKC misses two common pairs, so `〜`/`～` and `−`/`－` are mapped explicitly. Squared program marks compare as bracketed text (`🈟` as `[新]`), as Web displays them. Hiragana, katakana, kanji variants, and readings stay distinct: folding them needs a dictionary or adds false matches. There is no ranking, exclusion, or phrase syntax.
- **Filters.** Bands (none selects all three), one `service_id`, and optional start and end times. Times are Unix seconds and select programs that overlap the half-open interval, like guide reads. The API applies no implicit "from now" limit, because it would move between pages. Programs without a known start time are kept, since they cannot be ruled out, and are listed last. Channel names are not searched.
- **Order and pages.** Results are ordered by start time, band, service, and ID. Offsets, page sizes (32 by default, at most 64), and `total_count` follow the other lists. A page stays below the 4 MiB message limit at the SDK's field limits.
- **Partial failure.** If some selected bands cannot be read, the RPC succeeds and names them in `unavailable_broadcasting_types`; `total_count` covers the other bands. If no selected band can be read, the RPC fails with the first sanitized error. Failing on any unreadable band was rejected: one unsupported band would disable the default search permanently. MCP adds an explicit `complete` flag. Web says that the search is incomplete, never that nothing matched, and keeps saying so on later pages.
- **Cache use.** Searches share the guide snapshots, so results can be up to 24 hours old; reservation creation still checks live data. A search revalidates a snapshot in the background only when it is at least ten minutes old. Guide browsing keeps revalidating on every read, but a search reads three bands per page, and that load would delay the reservation that often follows. It also keeps pages of one search on the same snapshot in most cases. If a snapshot does change between pages, items can shift; a different `total_count` shows it, MCP documents it, and Web marks the search incomplete.
- **One guide fetch at a time.** The SDK sends one request at a time and counts queueing in its five-second deadline, so fetching a second band during a slow first one could fail without the device being at fault. Guide fetches of one device, including background ones, now wait for each other. Searches fetch missing bands before they revalidate cached ones.
- **Limits.** Authentication, the read method allowlists in API and Web, the four-request admission budget, the thirty-second deadline, and error sanitizing are unchanged. Validation happens before device access. Matching runs on a blocking thread because normalizing full guides takes longer than other reads. Queries are not logged.

A first search after a restart reads three full guides in sequence. On a slow device this can exceed thirty seconds; bands that were read stay cached, so repeating the search continues from there.

`unicode-normalization` becomes a direct dependency of the API. It was already in the lockfile.

### MCP

`search_programs` uses the read credential and the read-only annotations of [ADR 0007](0007-read-only-mcp.md). Each result has the same fields as a guide program, including everything that `create_reservation` requires. Times are RFC 3339 as in [ADR 0009](0009-mcp-programs-and-reservations.md).

### Web

The search runs only when submitted. It covers all configured devices, starts at the current time, and offers a band filter. Each device keeps its own offset, and **Show more** adds the next pages to the list. Identical airings from several devices are merged as in the guide, so a result opens the existing details dialog with the same recording-device choice and reservation flow. The filter for the loaded day is unchanged.

## Not included

Device-side search, automatic recording rules, saved searches, search across devices in one RPC, and a persistent index.

## Verification

Rust tests cover text normalization in both directions, keyword and filter rules, band-wide order and paging, half-open JST intervals, cache reuse, a stalled refresh of another band, unread bands, total failure and recovery, and rejection of invalid input without device access. MCP tests cover discovery, conversion, the `complete` flag, errors, and passing a result to `create_reservation`. Browser tests cover half-width Japanese input across days and bands in all three Web servers, paging, partial and total failure, several devices, and reserving a result.

Guide size, response time, text encoding variants, and the effect of reading three bands remain unverified on hardware.
