import { t, locale, setLocale, translatePage, type Message } from "./i18n";
import { createNasneClient, ReservationRecurrence, type Program, type Channel, type StorageInfo } from "@nasne-kit/api-client";
import { recurrenceText, reservationControls } from "./reservations";
import { readDevice } from "./device";
import { programSearch } from "./search";
import { channelKey, mergeGuide, sortPrograms, type LocatedProgram } from "./programs";
import { element, empty, fields, showError } from "./dom";
import { time, shortTime, today, guideWindow, guidePosition, guideNowPosition, capacityPercent, capacity, programText } from "./format";
import "./style.css";

const client = createNasneClient(location.origin);
const reservation = reservationControls(client, () => { void load(); });
const search = programSearch(client, program => programRow(program, "Program"));
const byId = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const views = { overview: "Overview", library: "Recordings", guide: "Program guide", reservations: "Reservations", devices: "Devices" } as const;
type View = keyof typeof views;
const refresh = byId<HTMLButtonElement>("refresh");
const status = byId("status");
const dialog = byId<HTMLDialogElement>("detail");
let view: View = "overview";
let reading: AbortController | undefined;
let recordings: LocatedProgram[] = [];
let guidePrograms: LocatedProgram[] = [];
let guideChannels: Channel[] = [];
type Offsets = Record<string, number>;
let recordingOffsets: Offsets[] = [{}], reservationOffsets: Offsets[] = [{}];
let nextRecording: Offsets | undefined, nextReservation: Offsets | undefined;
let guideStart = 0n, guideEnd = 0n;
const number = { format: (value: number) => value.toLocaleString(locale) };
const title = (program: Program) => programText(program.title ?? "").trim() || t("Untitled program");
function duration(value: number | undefined) {
  if (value === undefined) return t("Unknown duration");
  const hours = Math.floor(value / 3600);
  const minutes = Math.floor(value / 60) % 60;
  const seconds = value % 60;
  const parts = [];
  if (hours) parts.push(t("{hours} hr", { hours }));
  if (minutes) parts.push(t("{minutes} min", { minutes }));
  if (seconds || value === 0) parts.push(t("{seconds} sec", { seconds }));
  return parts.join(locale === "ja" ? "" : " ");
}

function reservationWarnings(program: Program) {
  const warnings: string[] = [];
  if (program.eventId === 65536) warnings.push(t("Target program not found"));
  if (program.conflictId !== undefined && program.conflictId > 0n) warnings.push(t("Reservation conflict (code {code})", { code: program.conflictId }));
  return warnings;
}

function showDetails(program: LocatedProgram, label: Message) {
  byId("detail-label").textContent = t(label);
  byId("detail-title").textContent = title(program);
  byId("detail-meta").textContent = `${programText(program.channelName ?? t("Unknown channel"))} · ${time(program.startTime)}`;
  byId("detail-description").textContent = programText(program.description ?? t("No description reported."));
  byId("detail-fields").replaceChildren(fields([
    [t("Device"), program.sources?.map(source => source.deviceId).join(", ") ?? program.deviceId],
    [t("ID"), program.id], [t("Duration"), duration(program.durationSeconds)],
    ...(label === "Reservation" ? [[t("Repeat"), recurrenceText(program)] as [string, string]] : []),
    [t("Storage ID"), program.storageId?.toString() ?? t("Unknown")],
    [t("Broadcasting type"), program.broadcastingType?.toString() ?? t("Unknown")],
    [t("Service / event ID"), `${program.serviceId ?? t("Unknown")} / ${program.eventId ?? t("Unknown")}`],
    [t("Genre codes"), program.genres.length ? program.genres.join(", ") : t("Unknown")],
    [t("Conflict code (raw)"), program.conflictId?.toString() ?? t("Unknown")],
  ]));
  if (label === "Reservation") for (const warning of reservationWarnings(program)) {
    const note = element("p", warning); note.className = "reservation-warning"; byId("detail-fields").append(note);
  }
  reservation.offer(program, label);
  dialog.showModal();
}

function programRow(program: LocatedProgram, label: Message) {
  const article = element("article");
  article.className = "recording-card";
  const button = element("button");
  button.type = "button";
  button.className = "recording-button";
  button.setAttribute("aria-label", `${t(label)}: ${title(program)}`);
  if (label === "Reservation") button.setAttribute("aria-description", reservationWarnings(program).join(". "));
  const channel = element("span", programText(program.channelName ?? t("Unknown channel")));
  channel.className = "recording-channel";
  const text = element("div");
  text.append(element("h3", title(program)), element("p", `${time(program.startTime)} · ${duration(program.durationSeconds)}`), element("p", program.deviceId));
  if (label === "Reservation") text.append(element("p", `${t("Repeat")}: ${recurrenceText(program)}`));
  if (label === "Reservation") for (const warning of reservationWarnings(program)) {
    const note = element("p", warning); note.className = "reservation-warning"; text.append(note);
  }
  const meta = element("div");
  meta.className = "recording-meta";
  const badge = element("span", t(label));
  badge.className = "badge neutral";
  meta.append(badge);
  button.append(channel, text, meta);
  button.addEventListener("click", () => showDetails(program, label));
  article.append(button);
  return article;
}

function renderPrograms(container: HTMLElement, programs: LocatedProgram[], label: Message, message: string) {
  container.querySelectorAll(":scope > article, :scope > .empty").forEach(node => node.remove());
  if (!programs.length && !container.childElementCount) empty(container, message);
  else container.append(...programs.map(program => programRow(program, label)));
}

function renderRecordings() {
  const query = byId<HTMLInputElement>("search").value.trim().toLocaleLowerCase();
  const genre = byId<HTMLSelectElement>("genre").value;
  const visible = recordings.filter(program => (!genre || program.genres.includes(Number(genre))) &&
    programText(`${program.title ?? ""} ${program.channelName ?? ""} ${program.description ?? ""}`).toLocaleLowerCase().includes(query));
  renderPrograms(byId("recordings"), visible, "Recording", recordings.length ? t("No recordings match this page's filters.") : t("No recordings reported."));
}

function pager(kind: "recording" | "reservation", count: number, total: number | undefined, offset: number) {
  byId(`${kind}-page`).textContent = total === undefined ? t("{count} on this page · Some devices unavailable", { count: number.format(count) }) : count ? t("{first}–{last} of {total}", { first: number.format(offset + 1), last: number.format(offset + count), total: number.format(total) }) : t("0 on this page · {total} total", { total: number.format(total) });
  byId<HTMLButtonElement>(`${kind}-prev`).disabled = (kind === "recording" ? recordingOffsets : reservationOffsets).length < 2;
  byId<HTMLButtonElement>(`${kind}-next`).disabled = (kind === "recording" ? nextRecording : nextReservation) === undefined;
}

function renderGuide() {
  const grid = byId("guide-grid");
  const scroll = grid.parentElement!;
  const { scrollTop, scrollLeft } = scroll;
  grid.replaceChildren();
  byId("guide-unknown").replaceChildren();
  const query = byId<HTMLInputElement>("guide-search").value.trim().toLocaleLowerCase();
  const heading = element("div");
  heading.className = "timeline-heading";
  heading.append(element("span", t("Time · JST")));
  const body = element("div");
  body.className = "timeline-body";
  const axis = element("div");
  axis.className = "timeline-axis";
  for (let hour = 0; hour < 24; hour++) {
    const label = element("span", shortTime(guideStart + BigInt(hour * 3600)));
    label.style.top = `${hour / 24 * 100}%`;
    axis.append(label);
  }
  body.append(axis);
  grid.append(heading, body);
  const unknown: LocatedProgram[] = [];
  for (const channel of guideChannels) {
    const programs = guidePrograms.filter(program => channelKey(program) === channelKey(channel));
    if (!programs.some(program => programText(program.title ?? "").trim())) continue;
    const items = programs.filter(program =>
      programText(`${program.title ?? ""} ${channel.name ?? ""}`).toLocaleLowerCase().includes(query));
    if (query && !items.length) continue;
    const name = element("div", programText(channel.name ?? t("Unknown channel")));
    name.className = "timeline-channel";
    name.append(element("small", channel.channelNumber === undefined ? t("Service {id}", { id: channel.serviceId }) : String(channel.channelNumber)));
    const track = element("div");
    track.className = "timeline-track";
    const lanes: bigint[] = [];
    for (const program of items) {
      const position = guidePosition(program.startTime, program.durationSeconds, guideStart, guideEnd);
      if (!position) { unknown.push(program); continue; }
      let lane = lanes.findIndex(end => end <= position.start);
      if (lane < 0) lane = lanes.length;
      lanes[lane] = position.end;
      const button = element("button");
      button.type = "button";
      button.className = "timeline-program";
      button.setAttribute("aria-label", `${t("Program")}: ${title(program)}`);
      button.style.top = `${position.top}%`;
      button.style.height = `${position.height}%`;
      button.dataset.lane = String(lane);
      button.append(element("small", `${shortTime(program.startTime)}–${shortTime(program.startTime! + BigInt(program.durationSeconds!))}`), element("strong", title(program)));
      button.addEventListener("click", () => showDetails(program, "Program"));
      track.append(button);
    }
    for (const button of track.querySelectorAll<HTMLButtonElement>(".timeline-program")) {
      button.style.left = `${Number(button.dataset.lane) / lanes.length * 100}%`;
      button.style.width = `${100 / lanes.length}%`;
    }
    heading.append(name);
    body.append(track);
  }
  grid.style.setProperty("--channel-count", String(Math.max(1, body.children.length - 1)));
  if (body.children.length > 1) {
    const now = element("div");
    now.id = "guide-now";
    now.className = "timeline-now";
    now.append(element("span"));
    body.append(now);
    updateGuideNow();
  } else {
    grid.replaceChildren();
    empty(grid, guideChannels.length ? t(query ? "No programs match this day's search." : "No programs reported for this day.") : t("No channels reported for this broadcast type."));
  }
  scroll.scrollTop = scrollTop;
  scroll.scrollLeft = scrollLeft;
  if (unknown.length) renderPrograms(byId("guide-unknown"), unknown, "Time or duration unknown", "");
}

function updateGuideNow() {
  const line = document.getElementById("guide-now");
  if (!line) return;
  const now = BigInt(Math.floor(Date.now() / 1000));
  const position = guideNowPosition(now, guideStart, guideEnd);
  line.hidden = position === undefined;
  if (position === undefined) return;
  line.style.top = `${position}%`;
  line.firstElementChild!.textContent = t("Now {time}", { time: shortTime(now) });
  line.setAttribute("aria-label", t("Current time: {time} JST", { time: shortTime(now) }));
}
setInterval(updateGuideNow, 15_000);

async function readSection<T>(container: HTMLElement, signal: AbortSignal, work: () => Promise<T>, deviceId?: string): Promise<T | undefined> {
  try { const result = await work(); signal.throwIfAborted(); return result; }
  catch (error) {
    signal.throwIfAborted(); showError(container, error);
    if (deviceId) container.lastElementChild!.textContent = `${deviceId}: ${container.lastElementChild!.textContent}`;
    return undefined;
  }
}

function clearView(active: View) {
  byId(active).querySelectorAll(":scope > .error, :scope > .empty").forEach(node => node.remove());
  for (const id of active === "overview" ? ["recent-recordings", "upcoming-reservations", "storage-summary", "warning-reservations", "warnings-note"]
    : active === "library" ? ["recordings"] : active === "reservations" ? ["reservation-list"]
    : active === "guide" ? ["guide-grid", "guide-notice", "guide-unknown"] : ["device", "storage"]) byId(id).replaceChildren();
  if (active === "overview") for (const id of ["recording-total", "reservation-total", "storage-free"]) byId(id).textContent = t("Unknown");
  if (active === "overview") {
    byId("reservation-warnings").hidden = false;
    byId("warnings-note").textContent = t("Reservation warnings have not been checked yet.");
  }
  if (active === "library") { recordings = []; byId("recording-page").textContent = ""; }
  if (active === "reservations") byId("reservation-page").textContent = "";
  if (active === "guide") { guidePrograms = []; guideChannels = []; }
  for (const id of ["recording-prev", "recording-next", "reservation-prev", "reservation-next"]) byId<HTMLButtonElement>(id).disabled = true;
}

async function load() {
  reading?.abort();
  const controller = new AbortController();
  reading = controller;
  const options = { signal: controller.signal };
  const active = view;
  clearView(active);
  reservation.configure([]);
  refresh.disabled = true;
  byId("results").setAttribute("aria-busy", "true");
  byId("updated").textContent = "";
  byId("connected-device").textContent = t("All devices");
  status.textContent = active === "devices" ? t("Reading device and storage…") : t("Reading {view}…", { view: locale === "en" ? views[active].toLowerCase() : t(views[active]) });
  let complete = true;
  try {
    const devices = await readSection(byId(active === "devices" ? "device" : active), options.signal, () => client.device.listDevices({}, options));
    if (!devices) {
      if (active === "devices") byId("storage").append(element("p", t("Storage is unavailable until devices can be listed.")));
      status.textContent = t("Unable to list devices. Refresh to try again.");
      return;
    }
    if (!devices.devices.length) {
      empty(byId(active === "devices" ? "device" : active), t("No devices configured."));
      if (active === "devices") byId("storage").append(element("p", t("No storage to display.")));
      status.textContent = t("No devices configured.");
      return;
    }
    const configured = devices.devices;
    byId("connected-device").textContent = configured.length === 1 ? configured[0]!.id : t("{count} devices", { count: configured.length });
    reservation.configure(configured);
    if (active === "devices" || active === "overview") {
      const results = await Promise.all(configured.map(async ({ id }) => {
        const device = element("article"), storage = element("article");
        device.className = storage.className = "device-group";
        if (active === "devices") {
          const statusBody = element("div"), storageBody = element("div");
          device.append(element("h3", id), statusBody); storage.append(element("h3", id), storageBody);
          byId("device").append(device); byId("storage").append(storage);
          return readDevice(client, id, options, statusBody, storageBody);
        }
        return readDevice(client, id, options, device, storage);
      }));
      options.signal.throwIfAborted();
      const storageComplete = results.every(result => result.complete);
      complete &&= storageComplete;
      if (active === "overview") {
        const summary = byId("storage-summary");
        if (!storageComplete) empty(summary, t("Storage summary unavailable. Check device details."));
        else {
          const infos: StorageInfo[] = results.flatMap(result => result.infos);
          if (!infos.length) empty(summary, t("No HDDs reported by the device."));
          else {
            const sum = (field: "freeBytes" | "usedBytes" | "totalBytes") => infos.every(info => info[field] !== undefined) ? infos.reduce((total, info) => total + info[field]!, 0n) : undefined;
            const free = sum("freeBytes"), used = sum("usedBytes"), total = sum("totalBytes");
            byId("storage-free").textContent = capacity(free);
            summary.append(fields([[t("Used"), capacity(used)], [t("Total"), capacity(total)]]));
            const percent = capacityPercent(used, total);
            if (percent !== undefined) {
              const meter = element("div"); meter.className = "capacity-bar"; meter.setAttribute("role", "meter");
              for (const [key, value] of Object.entries({ "aria-label": t("Total storage used"), "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": String(percent) })) meter.setAttribute(key, value);
              const fill = element("span"); fill.className = "used"; fill.style.width = `${percent}%`; meter.append(fill); summary.append(meter);
            }
          }
        }
      }
    }
    if (active === "overview" || active === "library") {
      const offsets = active === "library" ? recordingOffsets.at(-1)! : {};
      const container = byId(active === "library" ? "recordings" : "recent-recordings");
      const pages = await Promise.all(configured.map(async ({ id }) => {
        const offset = Object.hasOwn(offsets, id) ? offsets[id]! : 0;
        const result = await readSection(container, options.signal, () => client.program.listRecordings({ deviceId: id, offset, pageSize: active === "overview" ? 4 : 32 }, options), id);
        return { id, offset, result };
      }));
      const allRead = pages.every(page => page.result !== undefined);
      complete &&= allRead;
      const programs = sortPrograms(pages.flatMap(({ id, result }) => result?.recordings.map(program => ({ ...program, deviceId: id })) ?? []), true);
      const total = allRead ? pages.reduce((sum, page) => sum + page.result!.totalCount, 0) : undefined;
      if (active === "overview") {
        byId("recording-total").textContent = total === undefined ? t("Unknown") : number.format(total);
        renderPrograms(container, programs.slice(0, 4), "Recording", t("No recordings reported."));
      } else {
        recordings = programs;
        nextRecording = pages.some(page => page.result?.nextOffset !== undefined)
          ? Object.fromEntries(pages.map(({ id, offset, result }) => [id, result?.nextOffset ?? offset + (result?.recordings.length ?? 0)])) : undefined;
        const select = byId<HTMLSelectElement>("genre");
        const selected = select.value;
        select.replaceChildren(new Option(t("All genre codes"), ""), ...[...new Set(recordings.flatMap(p => p.genres))].sort((a, b) => a - b).map(code => new Option(t("Genre {code}", { code }), String(code))));
        select.value = [...select.options].some(o => o.value === selected) ? selected : "";
        renderRecordings(); pager("recording", recordings.length, total, pages.reduce((sum, page) => sum + Math.min(page.offset, page.result?.totalCount ?? page.offset), 0));
      }
    }
    if (active === "overview" || active === "reservations") {
      const offsets = active === "reservations" ? reservationOffsets.at(-1)! : {};
      const container = byId(active === "reservations" ? "reservation-list" : "upcoming-reservations");
      const warningList = byId("warning-reservations");
      const pages = await Promise.all(configured.map(async ({ id }) => {
        const offset = Object.hasOwn(offsets, id) ? offsets[id]! : 0;
        const result = await readSection(active === "overview" ? warningList : container, options.signal, () => client.program.listReservations({ deviceId: id, offset, pageSize: active === "overview" ? 64 : 32, includeRecurrence: true }, options), id);
        let checked = result !== undefined;
        if (active === "overview" && result) {
          const appendWarnings = (programs: Program[]) => warningList.append(...programs.filter(program => reservationWarnings(program).length).map(program => programRow({ ...program, deviceId: id }, "Reservation")));
          appendWarnings(result.reservations);
          let next = result.nextOffset;
          // Do not repeat a failing recurrence read for every page.
          const includeRecurrence = result.reservations.some(program => program.recurrence !== ReservationRecurrence.UNSPECIFIED);
          // shortcut: Check at most 16 pages per device per refresh; raise this if devices need larger reservation lists.
          for (let count = 1; next !== undefined && count < 16; count++) {
            const page = await readSection(warningList, options.signal, () => client.program.listReservations({ deviceId: id, offset: next, pageSize: 64, includeRecurrence }, options), id);
            if (!page) break;
            appendWarnings(page.reservations);
            next = page.nextOffset;
          }
          checked = next === undefined;
        }
        return { id, offset, result, checked };
      }));
      const allRead = pages.every(page => page.result !== undefined);
      complete &&= pages.every(page => page.checked);
      const programs = sortPrograms(pages.flatMap(({ id, result }) => result?.reservations.map(program => ({ ...program, deviceId: id })) ?? []));
      const total = allRead ? pages.reduce((sum, page) => sum + page.result!.totalCount, 0) : undefined;
      renderPrograms(container, active === "overview" ? programs.slice(0, 4) : programs, "Reservation", t("No reservations reported."));
      if (active === "overview") {
        byId("reservation-total").textContent = total === undefined ? t("Unknown") : number.format(total);
        const checked = pages.every(page => page.checked);
        const count = warningList.querySelectorAll("article").length;
        byId("warnings-note").textContent = checked ? t("{count} reservations need attention.", { count: number.format(count) })
          : !pages.some(page => page.result) ? t("Reservation warnings could not be checked. Refresh to try again.")
          : t("Reservation check incomplete. Some warnings may be missing. Refresh to check again.");
        byId("reservation-warnings").hidden = checked && !count;
      } else {
        nextReservation = pages.some(page => page.result?.nextOffset !== undefined)
          ? Object.fromEntries(pages.map(({ id, offset, result }) => [id, result?.nextOffset ?? offset + (result?.reservations.length ?? 0)])) : undefined;
        pager("reservation", programs.length, total, pages.reduce((sum, page) => sum + Math.min(page.offset, page.result?.totalCount ?? page.offset), 0));
      }
    }
    if (active === "guide") {
      const window = guideWindow(byId<HTMLInputElement>("guide-date").value);
      guideStart = window.start; guideEnd = window.end;
      const broadcastingType = Number(byId<HTMLSelectElement>("guide-band").value);
      const results = await Promise.all(configured.map(async ({ id }) => {
        const result = await readSection(byId("guide-notice"), options.signal, async () => {
          const programs = new Map<string, Program>();
          const channels = new Map<string, Channel>();
          let truncated = false;
          // Read four hours at a time to avoid applying the 256-program cap to the whole day.
          for (let start = window.start; start < window.end; start += 14400n) {
            const part = await client.program.getProgramGuide({ deviceId: id, broadcastingType, startTime: start, endTime: start + 14400n }, options);
            options.signal.throwIfAborted();
            for (const channel of part.channels) channels.set(channelKey(channel), channel);
            truncated ||= part.truncated;
            for (const program of part.programs) programs.set(program.id, program);
          }
          return { deviceId: id, programs: [...programs.values()], channels: [...channels.values()], truncated };
        }, id);
        if (result?.truncated) { const note = element("p", `${id}: ${t("Some programs in this day are omitted because a time window exceeded 256 programs.")}`); note.className = "error"; byId("guide-notice").append(note); }
        return result;
      }));
      complete &&= results.every(result => result !== undefined);
      const guide = mergeGuide(results.filter(result => result !== undefined));
      guidePrograms = guide.programs; guideChannels = guide.channels;
      renderGuide();
      const now = BigInt(Math.floor(Date.now() / 1000));
      const position = guideNowPosition(now, guideStart, guideEnd);
      byId("guide-grid").parentElement!.scrollTop = position === undefined ? 0 : Math.floor(Number(now - guideStart) / 3600) * 240;
    }
    status.textContent = complete ? t("All reads completed.") : t("Some reads failed. Refresh to try again.");
    if (complete) byId("updated").textContent = t("Last successful read: {time}", { time: time(BigInt(Math.floor(Date.now() / 1000))) });
  } catch (error) {
    if (!options.signal.aborted) { showError(byId(active), error); status.textContent = t("Read failed. Refresh to try again."); }
  } finally {
    if (!options.signal.aborted) { refresh.disabled = false; byId("results").setAttribute("aria-busy", "false"); }
  }
}

function route(focus = false) {
  search.clear();
  const hash = location.hash.slice(1);
  const next: View = Object.hasOwn(views, hash) ? hash as View : "overview";
  if (next !== view) { recordingOffsets = [{}]; reservationOffsets = [{}]; }
  view = next;
  for (const key of Object.keys(views) as View[]) {
    byId(key).hidden = key !== view;
    const link = document.querySelector<HTMLAnchorElement>(`nav a[href="#${key}"]`)!;
    if (key === view) link.setAttribute("aria-current", "page"); else link.removeAttribute("aria-current");
  }
  byId("breadcrumb").textContent = t(views[view]); document.title = `nasne-kit · ${t(views[view])}`;
  if (focus) { byId(`${view}-title`).focus({ preventScroll: true }); scrollTo(0, 0); }
  void load();
}

byId<HTMLInputElement>("guide-date").value = today();
for (const id of ["guide-date", "guide-band"]) byId(id).addEventListener("change", () => { void load(); });
byId("guide-search").addEventListener("input", renderGuide);
byId("search").addEventListener("input", renderRecordings); byId("genre").addEventListener("change", renderRecordings);
for (const kind of ["recording", "reservation"] as const) {
  byId(`${kind}-next`).addEventListener("click", () => { const next = kind === "recording" ? nextRecording : nextReservation; if (next !== undefined) { (kind === "recording" ? recordingOffsets : reservationOffsets).push(next); void load(); } });
  byId(`${kind}-prev`).addEventListener("click", () => { const offsets = kind === "recording" ? recordingOffsets : reservationOffsets; if (offsets.length > 1) { offsets.pop(); void load(); } });
}
refresh.addEventListener("click", () => { void load(); });
byId("close-detail").addEventListener("click", () => dialog.close());
addEventListener("hashchange", () => route(true));
const language = byId<HTMLSelectElement>("language");
language.value = locale;
translatePage();
language.addEventListener("change", () => {
  setLocale(language.value === "ja" ? "ja" : "en");
  for (const modal of document.querySelectorAll<HTMLDialogElement>("dialog[open]")) modal.close();
  byId("write-feedback").hidden = true;
  translatePage();
  route();
});
route();
