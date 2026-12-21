import { t, locale, setLocale, translatePage, type Message } from "./i18n";
import { createNasneClient, type Program, type Channel } from "@nasne-kit/api-client";
import { reservationControls } from "./reservations";
import { readDevice } from "./device";
import { element, empty, fields, showError } from "./dom";
import { time, shortTime, today, guideWindow, guidePosition, guideNowPosition, capacityPercent, capacity, programText } from "./format";
import "./style.css";

const client = createNasneClient(location.origin);
const reservation = reservationControls(client, () => { void load(); });
const byId = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const views = { overview: "Overview", library: "Recordings", guide: "Program guide", reservations: "Reservations", devices: "Devices" } as const;
type View = keyof typeof views;
const refresh = byId<HTMLButtonElement>("refresh");
const status = byId("status");
const dialog = byId<HTMLDialogElement>("detail");
let view: View = "overview";
let reading: AbortController | undefined;
let recordings: Program[] = [];
let guidePrograms: Program[] = [];
let guideChannels: Channel[] = [];
let recordingOffsets = [0], reservationOffsets = [0];
let nextRecording: number | undefined, nextReservation: number | undefined;
let guideStart = 0n, guideEnd = 0n;
const deviceSelect = byId<HTMLSelectElement>("device-select");
const deviceKey = "nasne-kit.device";
let selectedDevice = "";
try { selectedDevice = localStorage.getItem(deviceKey) ?? ""; } catch { /* Storage may be disabled. */ }
const number = { format: (value: number) => value.toLocaleString(locale) };
const title = (program: Program) => programText(program.title ?? "").trim() || t("Untitled program");
const duration = (value: number | undefined) => value === undefined ? t("Unknown duration") : t("{seconds} seconds", { seconds: value });

function reservationWarnings(program: Program) {
  const warnings: string[] = [];
  if (program.eventId === 65536) warnings.push(t("Target program not found"));
  if (program.conflictId !== undefined && program.conflictId > 0n) warnings.push(t("Reservation conflict (code {code})", { code: program.conflictId }));
  return warnings;
}

function showDetails(program: Program, label: Message) {
  byId("detail-label").textContent = t(label);
  byId("detail-title").textContent = title(program);
  byId("detail-meta").textContent = `${programText(program.channelName ?? t("Unknown channel"))} · ${time(program.startTime)}`;
  byId("detail-description").textContent = programText(program.description ?? t("No description reported."));
  byId("detail-fields").replaceChildren(fields([
    [t("ID"), program.id], [t("Duration"), duration(program.durationSeconds)],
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

function programRow(program: Program, label: Message) {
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
  text.append(element("h3", title(program)), element("p", `${time(program.startTime)} · ${duration(program.durationSeconds)}`));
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

function renderPrograms(container: HTMLElement, programs: Program[], label: Message, message: string) {
  container.replaceChildren();
  if (!programs.length) empty(container, message);
  else container.append(...programs.map(program => programRow(program, label)));
}

function renderRecordings() {
  const query = byId<HTMLInputElement>("search").value.trim().toLocaleLowerCase();
  const genre = byId<HTMLSelectElement>("genre").value;
  const visible = recordings.filter(program => (!genre || program.genres.includes(Number(genre))) &&
    programText(`${program.title ?? ""} ${program.channelName ?? ""} ${program.description ?? ""}`).toLocaleLowerCase().includes(query));
  renderPrograms(byId("recordings"), visible, "Recording", recordings.length ? t("No recordings match this page's filters.") : t("No recordings reported."));
}

function pager(kind: "recording" | "reservation", count: number, total: number, offset: number) {
  byId(`${kind}-page`).textContent = count ? t("{first}–{last} of {total}", { first: number.format(offset + 1), last: number.format(offset + count), total: number.format(total) }) : t("0 on this page · {total} total", { total: number.format(total) });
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
  const unknown: Program[] = [];
  for (const channel of guideChannels) {
    const programs = guidePrograms.filter(program => program.networkId === channel.networkId && program.transportStreamId === channel.transportStreamId && program.serviceId === channel.serviceId);
    if (programs.length && !programs.some(program => programText(program.title ?? "").trim())) continue;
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
    if (!items.length) { const note = element("p", t("No programs reported for this day.")); note.className = "empty-channel"; track.append(note); }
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

async function readSection<T>(container: HTMLElement, signal: AbortSignal, work: () => Promise<T>): Promise<T | undefined> {
  try { const result = await work(); signal.throwIfAborted(); return result; }
  catch (error) { signal.throwIfAborted(); showError(container, error); return undefined; }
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
  reservation.configure("", false);
  refresh.disabled = true;
  byId("results").setAttribute("aria-busy", "true");
  byId("updated").textContent = "";
  byId("connected-device").textContent = t("Configured device");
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
    // Keep the saved selection while it is still configured; otherwise use the first device.
    const device = devices.devices.find(d => d.id === selectedDevice) ?? devices.devices[0];
    const deviceId = device.id;
    selectedDevice = deviceId;
    deviceSelect.replaceChildren(...devices.devices.map(d => new Option(d.id, d.id)));
    deviceSelect.value = deviceId;
    deviceSelect.hidden = devices.devices.length < 2;
    if (devices.devices.length > 1) byId("connected-device").textContent = deviceId;
    reservation.configure(deviceId, device.reservationWritesEnabled);
    if (active === "devices" || active === "overview") {
      const result = await readDevice(client, deviceId, options);
      complete = result.complete;
      if (result.name !== undefined) byId("connected-device").textContent = result.name;
      if (active === "overview") {
        const summary = byId("storage-summary");
        if (!complete) empty(summary, t("Storage summary unavailable. Check device details."));
        else if (!result.infos.length) empty(summary, t("No HDDs reported by the device."));
        else {
          const sum = (field: "freeBytes" | "usedBytes" | "totalBytes") => result.infos.every(info => info[field] !== undefined) ? result.infos.reduce((total, info) => total + info[field]!, 0n) : undefined;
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
    if (active === "overview" || active === "library") {
      const offset = active === "library" ? recordingOffsets.at(-1)! : 0;
      const container = byId(active === "library" ? "recordings" : "recent-recordings");
      const result = await readSection(container, options.signal, () => client.program.listRecordings({ deviceId, offset, pageSize: active === "overview" ? 4 : 32 }, options));
      if (!result) complete = false;
      else if (active === "overview") { byId("recording-total").textContent = number.format(result.totalCount); renderPrograms(container, result.recordings, "Recording", t("No recordings reported.")); }
      else {
        recordings = result.recordings;
        nextRecording = result.nextOffset;
        const select = byId<HTMLSelectElement>("genre");
        const selected = select.value;
        select.replaceChildren(new Option(t("All genre codes"), ""), ...[...new Set(recordings.flatMap(p => p.genres))].sort((a, b) => a - b).map(code => new Option(t("Genre {code}", { code }), String(code))));
        select.value = [...select.options].some(o => o.value === selected) ? selected : "";
        renderRecordings(); pager("recording", recordings.length, result.totalCount, offset);
      }
    }
    if (active === "overview" || active === "reservations") {
      const offset = active === "reservations" ? reservationOffsets.at(-1)! : 0;
      const container = byId(active === "reservations" ? "reservation-list" : "upcoming-reservations");
      const warningList = byId("warning-reservations");
      const result = await readSection(active === "overview" ? warningList : container, options.signal, () => client.program.listReservations({ deviceId, offset, pageSize: active === "overview" ? 64 : 32 }, options));
      if (!result) {
        complete = false;
        if (active === "overview") byId("warnings-note").textContent = t("Reservation warnings could not be checked. Refresh to try again.");
      }
      else {
        renderPrograms(container, active === "overview" ? result.reservations.slice(0, 4) : result.reservations, "Reservation", t("No reservations reported."));
        if (active === "overview") {
          byId("reservation-total").textContent = number.format(result.totalCount);
          byId("warnings-note").textContent = t("Checking reservations…");
          const appendWarnings = (programs: Program[]) => warningList.append(...programs.filter(program => reservationWarnings(program).length).map(program => programRow(program, "Reservation")));
          appendWarnings(result.reservations);
          let next = result.nextOffset;
          // shortcut: Check at most 16 pages per refresh; raise this if devices need larger reservation lists.
          for (let pages = 1; next !== undefined && pages < 16; pages++) {
            const page = await readSection(warningList, options.signal, () => client.program.listReservations({ deviceId, offset: next, pageSize: 64 }, options));
            if (!page) break;
            appendWarnings(page.reservations);
            next = page.nextOffset;
          }
          const checked = next === undefined;
          if (!checked) complete = false;
          byId("warnings-note").textContent = checked ? t("{count} reservations need attention.", { count: number.format(warningList.childElementCount) }) : t("Reservation check incomplete. Some warnings may be missing. Refresh to check again.");
          byId("reservation-warnings").hidden = checked && !warningList.childElementCount;
        }
        else { nextReservation = result.nextOffset; pager("reservation", result.reservations.length, result.totalCount, offset); }
      }
    }
    if (active === "guide") {
      const window = guideWindow(byId<HTMLInputElement>("guide-date").value);
      guideStart = window.start; guideEnd = window.end;
      const broadcastingType = Number(byId<HTMLSelectElement>("guide-band").value);
      const result = await readSection(byId("guide-notice"), options.signal, async () => {
        const programs = new Map<string, Program>();
        let channels: Channel[] = [];
        let truncated = false;
        // Read four hours at a time to avoid applying the 256-program cap to the whole day.
        for (let start = window.start; start < window.end; start += 14400n) {
          const part = await client.program.getProgramGuide({ deviceId, broadcastingType, startTime: start, endTime: start + 14400n }, options);
          options.signal.throwIfAborted();
          channels = part.channels;
          truncated ||= part.truncated;
          for (const program of part.programs) programs.set(program.id, program);
        }
        return { programs: [...programs.values()], channels, truncated };
      });
      if (!result) complete = false;
      else {
        guidePrograms = result.programs; guideChannels = result.channels;
        if (result.truncated) { const note = element("p", t("Some programs in this day are omitted because a time window exceeded 256 programs.")); note.className = "error"; byId("guide-notice").append(note); }
        renderGuide();
        const now = BigInt(Math.floor(Date.now() / 1000));
        const position = guideNowPosition(now, guideStart, guideEnd);
        byId("guide-grid").parentElement!.scrollTop = position === undefined ? 0 : Math.floor(Number(now - guideStart) / 3600) * 240;
      }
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
  const hash = location.hash.slice(1);
  const next: View = Object.hasOwn(views, hash) ? hash as View : "overview";
  if (next !== view) { recordingOffsets = [0]; reservationOffsets = [0]; }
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
deviceSelect.addEventListener("change", () => {
  selectedDevice = deviceSelect.value;
  try { localStorage.setItem(deviceKey, selectedDevice); } catch { /* Keep the selection for this session. */ }
  recordingOffsets = [0]; reservationOffsets = [0];
  for (const modal of document.querySelectorAll<HTMLDialogElement>("dialog[open]")) modal.close();
  byId("write-feedback").hidden = true;
  void load();
});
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
