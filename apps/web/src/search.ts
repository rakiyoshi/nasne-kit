import { createNasneClient, type Program } from "@nasne-kit/api-client";
import { element, empty, showError } from "./dom";
import { locale, t } from "./i18n";
import { mergeGuide, type LocatedProgram } from "./programs";

/** Keyword search over every stored date and band, separate from the loaded day. */
export function programSearch(client: ReturnType<typeof createNasneClient>, row: (program: LocatedProgram) => HTMLElement) {
  const node = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
  const results = node("program-results"), summary = node("program-summary"), notice = node("program-notice");
  const matches = node("program-matches"), more = node<HTMLButtonElement>("program-more");
  // Each device has its own cursor; an undefined offset means that it has no more pages.
  // Bands missed on any page, and a changed total, leave gaps that later pages cannot fill.
  type Source = { deviceId: string; offset: number | undefined; programs: Program[]; missing: Set<number>; total?: number; changed?: boolean };
  let running: AbortController | undefined;
  let sources: Source[] = [];
  let criteria: { query: string; broadcastingTypes: number[]; startTime: bigint };

  async function read(signal: AbortSignal) {
    summary.textContent = t("Searching…");
    notice.replaceChildren();
    more.hidden = true;
    results.setAttribute("aria-busy", "true");
    let complete = true;
    try {
      if (!sources.length) {
        const { devices } = await client.device.listDevices({}, { signal });
        sources = devices.map(({ id }) => ({ deviceId: id, offset: 0, programs: [], missing: new Set() }));
      }
      await Promise.all(sources.map(async source => {
        if (source.offset === undefined) return;
        try {
          const page = await client.program.searchPrograms({ deviceId: source.deviceId, ...criteria, offset: source.offset }, { signal });
          signal.throwIfAborted();
          source.programs.push(...page.programs);
          source.offset = page.nextOffset;
          source.changed ||= source.total !== undefined && source.total !== page.totalCount;
          source.total = page.totalCount;
          for (const band of page.unavailableBroadcastingTypes) source.missing.add(band);
        } catch (error) {
          signal.throwIfAborted();
          complete = false;
          showError(notice, error);
          notice.lastElementChild!.textContent = `${source.deviceId}: ${notice.lastElementChild!.textContent}`;
        }
      }));
    } catch (error) {
      if (signal.aborted) return;
      complete = false;
      showError(notice, error);
    }
    if (signal.aborted) return;
    for (const { deviceId, missing, changed } of sources) {
      if (changed) complete = false;
      if (!missing.size) continue;
      complete = false;
      const bands = [...missing].map(band => band === 2 ? t("Terrestrial") : band === 3 ? "BS" : "CS").join(", ");
      const text = element("p", t("{device}: {bands} could not be searched. Search again to retry.", { device: deviceId, bands }));
      text.className = "error";
      text.setAttribute("role", "alert");
      notice.append(text);
    }
    const { programs } = mergeGuide(sources.map(source => ({ ...source, channels: [] })));
    matches.replaceChildren(...programs.map(row));
    const remaining = sources.some(source => source.offset !== undefined);
    const count = programs.length.toLocaleString(locale);
    if (!programs.length && complete) empty(matches, t("No upcoming programs match."));
    summary.textContent = !complete ? t("Search incomplete. Some matches may be missing.")
      : remaining ? t("{count} programs shown. More are available.", { count }) : t("{count} programs found.", { count });
    more.hidden = !remaining;
    results.setAttribute("aria-busy", "false");
  }

  function start() {
    running?.abort();
    running = new AbortController();
    void read(running.signal);
  }

  function clear() {
    running?.abort();
    sources = [];
    results.hidden = true;
    matches.replaceChildren();
    notice.replaceChildren();
    summary.textContent = "";
  }

  node("program-search").addEventListener("submit", event => {
    event.preventDefault();
    const query = node<HTMLInputElement>("program-query").value.trim();
    clear();
    if (!query) return;
    const band = node<HTMLSelectElement>("program-band").value;
    // Keep the start fixed so that later pages continue the same search.
    criteria = { query, broadcastingTypes: band ? [Number(band)] : [], startTime: BigInt(Math.floor(Date.now() / 1000)) };
    results.hidden = false;
    start();
  });
  more.addEventListener("click", start);
  node("program-clear").addEventListener("click", clear);
  return { clear };
}
