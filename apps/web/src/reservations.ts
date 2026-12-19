import { t } from "./i18n";
import { createNasneClient, Code, ConnectError, type Program } from "@nasne-kit/api-client";
import { programText, time } from "./format";

export function reservationControls(client: ReturnType<typeof createNasneClient>, refresh: () => void) {
  const node = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
  const detail = node<HTMLDialogElement>("detail");
  const dialog = node<HTMLDialogElement>("confirm-reservation");
  const action = node<HTMLButtonElement>("reservation-action");
  const confirm = node<HTMLButtonElement>("confirm-reservation-action");
  const dismiss = node<HTMLButtonElement>("dismiss-reservation");
  let enabled = false, deviceId = "", busy = false;
  let selected: { program: Program; kind: "create" | "cancel" } | undefined;
  let pending: { program: Program; kind: "create" | "cancel"; deviceId: string; operationId: string } | undefined;

  action.addEventListener("click", () => {
    if (!enabled || !selected || busy) return;
    pending = { ...selected, deviceId, operationId: crypto.randomUUID() };
    node("confirm-title").textContent = pending.kind === "create" ? t("Create reservation?") : t("Cancel reservation?");
    node("confirm-program").textContent = `${programText(pending.program.title ?? "").trim() || t("Untitled program")} · ${time(pending.program.startTime)}`;
    node("confirm-summary").textContent = pending.kind === "create" ? t("One time · DR · Internal HDD. The current guide and reservation conflicts will be checked before creating.") : t("This removes the selected one-off reservation. The current reservation will be checked before cancelling.");
    node("confirm-error").hidden = true;
    confirm.disabled = false;
    confirm.textContent = pending.kind === "create" ? t("Create reservation") : t("Cancel reservation");
    node("write-feedback").hidden = true;
    dialog.showModal();
    dismiss.focus();
  });
  dismiss.addEventListener("click", () => { if (!busy) dialog.close(); });
  dialog.addEventListener("cancel", event => { if (busy) event.preventDefault(); });
  confirm.addEventListener("click", async () => {
    if (!pending || busy || confirm.disabled) return;
    busy = true;
    for (const id of ["language", "device-select"]) node<HTMLSelectElement>(id).disabled = true;
    confirm.disabled = true;
    dismiss.disabled = true;
    dialog.setAttribute("aria-busy", "true");
    const { program, kind, deviceId: id, operationId } = pending;
    try {
      const options = { timeoutMs: 30_000 };
      if (kind === "create") await client.reservation.createReservation({ deviceId: id, operationId, broadcastingType: program.broadcastingType, networkId: program.networkId, transportStreamId: program.transportStreamId, serviceId: program.serviceId, eventId: program.eventId, startTime: program.startTime, durationSeconds: program.durationSeconds }, options);
      else await client.reservation.cancelReservation({ deviceId: id, operationId, reservationId: program.id, expectedStartTime: program.startTime, expectedServiceId: program.serviceId, expectedEventId: program.eventId, expectedBroadcastingType: program.broadcastingType, expectedDurationSeconds: program.durationSeconds }, options);
      dialog.close(); detail.close();
      node("write-feedback").textContent = kind === "create" ? t("Reservation created and confirmed.") : t("Reservation cancelled and confirmed.");
      node("write-feedback").hidden = false;
      refresh();
    } catch (error) {
      const code = error instanceof ConnectError ? error.code : Code.Unknown;
      node("confirm-error").textContent = code === Code.Unauthenticated || code === Code.PermissionDenied
        ? t("Reservation writes are unavailable. Check the write-token configuration on Web and API.")
        : code === Code.DataLoss ? t("Device reservation data could not be verified. No reservation change was sent. Check the API logs and refresh.")
        : code === Code.AlreadyExists ? t("This program is already reserved, or the operation was already used. Refresh reservations.")
        : code === Code.FailedPrecondition || code === Code.NotFound || code === Code.InvalidArgument ? t("The reservation could not be changed. The program may have changed, started, or conflicted with another reservation. Refresh before making a new attempt.")
        : t("The result is unknown. Refresh reservations to check the device before making any new attempt. This operation will not be sent again automatically.");
      node("confirm-error").hidden = false;
    } finally {
      busy = false;
      for (const id of ["language", "device-select"]) node<HTMLSelectElement>(id).disabled = false;
      dismiss.disabled = false;
      dialog.setAttribute("aria-busy", "false");
    }
  });
  return {
    configure(id: string, writable: boolean) {
      deviceId = id; enabled = writable;
      node("access-tag").textContent = enabled ? t("Write access") : t("Read only");
      node("access-note").textContent = enabled ? t("Manual refresh · Reservations enabled") : t("Manual refresh · Read only");
      node("reservation-note").textContent = enabled ? t("Create from Program guide. Only future one-off reservations can be cancelled. Warnings use device-reported event and conflict codes.") : t("Reservation creation and cancellation are not available. Warnings use device-reported event and conflict codes.");
      if (!enabled) action.hidden = true;
    },
    offer(program: Program, label: string) {
      const future = program.startTime !== undefined && program.startTime > BigInt(Math.floor(Date.now() / 1000));
      const kind = label === "Program" ? "create" : label === "Reservation" ? "cancel" : undefined;
      const known = program.broadcastingType !== undefined && program.serviceId !== undefined && program.eventId !== undefined && program.durationSeconds !== undefined;
      const canCreate = program.networkId !== undefined && program.transportStreamId !== undefined && program.eventId !== 0 && (program.durationSeconds ?? 0) > 0;
      selected = kind ? { program, kind } : undefined;
      action.hidden = !(enabled && future && known && kind && (kind === "cancel" || canCreate));
      action.textContent = kind === "create" ? t("Reserve program") : t("Cancel reservation");
    },
  };
}
