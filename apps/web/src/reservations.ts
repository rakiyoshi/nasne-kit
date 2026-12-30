import { t } from "./i18n";
import { createNasneClient, Code, ConnectError, ReservationRecurrence as Recurrence, type Program, type Device } from "@nasne-kit/api-client";
import type { LocatedProgram, ProgramSource } from "./programs";
import { programText, shortTime, time, weekday } from "./format";

const slot = (program: Program) => program.startTime === undefined ? undefined
  : { weekday: weekday(program.startTime), time: shortTime(program.startTime) };

/** Unread and unrecognized rules are both unknown, never one-time. */
export function recurrenceText(program: Program) {
  switch (program.recurrence) {
    case Recurrence.ONCE: return t("One time");
    case Recurrence.DAILY: return t("Daily");
    case Recurrence.MONDAY_TO_FRIDAY: return t("Monday to Friday");
    case Recurrence.MONDAY_TO_SATURDAY: return t("Monday to Saturday");
    case Recurrence.WEEKLY: return weeklyText(program);
    default: return t("Unknown");
  }
}

function weeklyText(program: Program) {
  const values = slot(program);
  return values ? t("Weekly · {weekday} {time} JST", values) : t("Weekly");
}

/** Mirrors the API's cancellation conditions; the API still decides. */
function cancellable(program: Program) {
  const { startTime, durationSeconds } = program;
  if (startTime === undefined || durationSeconds === undefined || program.broadcastingType === undefined || program.serviceId === undefined) return false;
  const now = BigInt(Math.floor(Date.now() / 1000));
  if (program.recurrence === Recurrence.ONCE) return program.eventId !== undefined && startTime > now;
  // A series without a target program may lack an event ID and stay listed after its slot ended.
  return program.recurrence === Recurrence.WEEKLY && (startTime > now || startTime + BigInt(durationSeconds) <= now);
}

export function reservationControls(client: ReturnType<typeof createNasneClient>, refresh: () => void) {
  const node = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
  const detail = node<HTMLDialogElement>("detail");
  const dialog = node<HTMLDialogElement>("confirm-reservation");
  const action = node<HTMLButtonElement>("reservation-action");
  const confirm = node<HTMLButtonElement>("confirm-reservation-action");
  const dismiss = node<HTMLButtonElement>("dismiss-reservation");
  const target = node<HTMLSelectElement>("recording-device");
  const repeat = node<HTMLSelectElement>("recurrence");
  const controls = ["language", "recording-device", "recurrence"];
  let devices: Device[] = [], busy = false;
  let selected: { sources: ProgramSource[]; kind: "create" | "cancel" } | undefined;
  let pending: { program: Program; kind: "create" | "cancel"; recurrence: Recurrence; deviceId: string; operationId: string } | undefined;

  action.addEventListener("click", () => {
    if (!selected || busy) return;
    const source = selected.sources.find(source => source.deviceId === target.value);
    if (!source) return;
    const create = selected.kind === "create";
    const { program } = source;
    const recurrence = !create ? program.recurrence : repeat.value === "weekly" ? Recurrence.WEEKLY : Recurrence.ONCE;
    const weekly = recurrence === Recurrence.WEEKLY;
    const values = slot(program);
    if (!values) return;
    pending = { ...source, kind: selected.kind, recurrence, operationId: crypto.randomUUID() };
    node("confirm-title").textContent = create ? weekly ? t("Create weekly reservation?") : t("Create reservation?")
      : weekly ? t("Cancel the whole weekly series?") : t("Cancel reservation?");
    node("confirm-program").textContent = `${programText(program.title ?? "").trim() || t("Untitled program")} · ${time(program.startTime)} (${values.weekday})`;
    node("confirm-device").textContent = `${t("Device")}: ${pending.deviceId}`;
    node("confirm-summary").textContent = create
      ? weekly ? t("Every {weekday} at {time} JST · DR · Internal HDD. This reserves the whole weekly series. The current guide and reservation conflicts will be checked before creating.", values) : t("One time · DR · Internal HDD. The current guide and reservation conflicts will be checked before creating.")
      : weekly ? t("This removes the whole series, every {weekday} at {time} JST, not just one broadcast. No later broadcast will be recorded. The current reservation will be checked before cancelling.", values) : t("This removes the selected one-off reservation. The current reservation will be checked before cancelling.");
    node("confirm-error").hidden = true;
    confirm.disabled = false;
    confirm.textContent = create ? weekly ? t("Create weekly reservation") : t("Create reservation")
      : weekly ? t("Cancel weekly series") : t("Cancel reservation");
    node("write-feedback").hidden = true;
    dialog.showModal();
    dismiss.focus();
  });
  dismiss.addEventListener("click", () => { if (!busy) dialog.close(); });
  dialog.addEventListener("cancel", event => { if (busy) event.preventDefault(); });
  confirm.addEventListener("click", async () => {
    if (!pending || busy || confirm.disabled) return;
    busy = true;
    for (const id of controls) node<HTMLSelectElement>(id).disabled = true;
    confirm.disabled = true;
    dismiss.disabled = true;
    dialog.setAttribute("aria-busy", "true");
    const { program, kind, recurrence, deviceId: id, operationId } = pending;
    const weekly = recurrence === Recurrence.WEEKLY;
    const fail = (message: string) => { node("confirm-error").textContent = message; node("confirm-error").hidden = false; };
    try {
      const options = { timeoutMs: 30_000 };
      if (kind === "create") {
        const created = await client.reservation.createReservation({ deviceId: id, operationId, broadcastingType: program.broadcastingType, networkId: program.networkId, transportStreamId: program.transportStreamId, serviceId: program.serviceId, eventId: program.eventId, startTime: program.startTime, durationSeconds: program.durationSeconds, recurrence }, options);
        // An API without recurrence support ignores the field and records once.
        if (weekly && created.recurrence !== Recurrence.WEEKLY) {
          fail(t("A reservation was created, but it was not confirmed as weekly. It may record only once. Check Reservations before making any new attempt. The API may be older than Web."));
          return;
        }
      } else await client.reservation.cancelReservation({ deviceId: id, operationId, reservationId: program.id, expectedStartTime: program.startTime, expectedServiceId: program.serviceId, expectedEventId: program.eventId, expectedBroadcastingType: program.broadcastingType, expectedDurationSeconds: program.durationSeconds, expectedRecurrence: recurrence }, options);
      dialog.close(); detail.close();
      node("write-feedback").textContent = kind === "create"
        ? weekly ? t("Weekly reservation created and confirmed.") : t("Reservation created and confirmed.")
        : weekly ? t("Weekly series cancelled and confirmed.") : t("Reservation cancelled and confirmed.");
      node("write-feedback").hidden = false;
      refresh();
    } catch (error) {
      const code = error instanceof ConnectError ? error.code : Code.Unknown;
      fail(code === Code.Unauthenticated || code === Code.PermissionDenied
        ? t("Reservation writes are unavailable. Check the write-token configuration on Web and API.")
        : code === Code.DataLoss ? t("Device reservation data could not be verified. No reservation change was sent. Check the API logs and refresh.")
        : code === Code.AlreadyExists ? weekly ? t("This program or its weekly slot is already reserved, or the operation was already used. Refresh reservations.") : t("This program is already reserved, or the operation was already used. Refresh reservations.")
        : code === Code.FailedPrecondition || code === Code.NotFound || code === Code.InvalidArgument ? t("The reservation could not be changed. The program may have changed, started, or conflicted with another reservation. Refresh before making a new attempt.")
        : t("The result is unknown. Refresh reservations to check the device before making any new attempt. This operation will not be sent again automatically."));
    } finally {
      busy = false;
      for (const id of controls) node<HTMLSelectElement>(id).disabled = false;
      dismiss.disabled = false;
      dialog.setAttribute("aria-busy", "false");
    }
  });
  return {
    configure(configured: Device[]) {
      devices = configured;
      selected = undefined;
      const enabled = devices.some(device => device.reservationWritesEnabled);
      for (const id of ["recording-device-field", "recurrence-field", "recurrence-note"]) node(id).hidden = true;
      action.hidden = true;
      node("access-note").textContent = enabled ? t("Manual refresh · Reservations enabled") : t("Manual refresh · Read only");
      node("reservation-note").textContent = enabled ? t("Create from Program guide. Future one-time reservations and weekly series that are not on air can be cancelled. Other repeat rules are display only. Warnings use device-reported event and conflict codes.") : t("Reservation creation and cancellation are not available. Warnings use device-reported event and conflict codes.");
    },
    offer(program: LocatedProgram, label: string) {
      const future = program.startTime !== undefined && program.startTime > BigInt(Math.floor(Date.now() / 1000));
      const kind = label === "Program" ? "create" : label === "Reservation" ? "cancel" : undefined;
      const known = program.broadcastingType !== undefined && program.serviceId !== undefined && program.eventId !== undefined && program.durationSeconds !== undefined;
      const canCreate = future && known && program.networkId !== undefined && program.transportStreamId !== undefined && program.eventId !== 0 && (program.durationSeconds ?? 0) > 0;
      const sources = (program.sources ?? [{ deviceId: program.deviceId, program }])
        .filter(source => devices.some(device => device.id === source.deviceId && device.reservationWritesEnabled));
      selected = kind ? { sources, kind } : undefined;
      target.replaceChildren(...sources.map(source => new Option(source.deviceId, source.deviceId)));
      action.hidden = !(sources.length && (kind === "create" ? canCreate : kind === "cancel" && cancellable(program)));
      node("recording-device-field").hidden = action.hidden || kind !== "create";
      node("recurrence-field").hidden = node("recording-device-field").hidden;
      repeat.replaceChildren(new Option(t("One time"), "once"), new Option(weeklyText(program), "weekly"));
      const fixed = kind === "cancel" && sources.length > 0 && program.recurrence !== Recurrence.ONCE && program.recurrence !== Recurrence.WEEKLY;
      const unknown = recurrenceText(program) === t("Unknown");
      node("recurrence-note").hidden = !fixed;
      node("recurrence-note").textContent = !fixed ? "" : unknown
        ? t("This reservation cannot be cancelled here because its repeat rule is unknown.")
        : t("This repeat rule is display only. It cannot be cancelled here.");
      action.textContent = kind === "create" ? t("Reserve program") : program.recurrence === Recurrence.WEEKLY ? t("Cancel weekly series") : t("Cancel reservation");
    },
  };
}
