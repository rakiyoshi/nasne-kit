import { createNasneClient, type StorageInfo } from "@nasne-kit/api-client";
import { element, empty, fields, showError } from "./dom";

const number = new Intl.NumberFormat("en-US");
const value = (input: bigint | number | undefined) => input === undefined ? "Unknown" : input.toString();
const bytes = (input: bigint | undefined) => input === undefined ? "Unknown" : `${number.format(input)} bytes`;

export async function readDevice(client: ReturnType<typeof createNasneClient>, deviceId: string, options: { signal: AbortSignal }) {
  const device = document.querySelector<HTMLElement>("#device")!;
  const storage = document.querySelector<HTMLElement>("#storage")!;
  device.replaceChildren(fields([["Device ID", deviceId]]));
  storage.replaceChildren();
  let complete = true;
  let name: string | undefined;
  const infos: StorageInfo[] = [];
  try {
    const result = await client.device.getDeviceStatus({ deviceId }, options);
    options.signal.throwIfAborted();
    name = result.name;
    device.append(fields([
      ["Name", result.name], ["Tuning status (raw)", value(result.tuningStatus?.status)],
      ["Network ID", value(result.tuningStatus?.networkId)],
      ["Transport stream ID", value(result.tuningStatus?.transportStreamId)],
      ["Service ID", value(result.tuningStatus?.serviceId)],
    ]));
  } catch (error) {
    options.signal.throwIfAborted();
    showError(device, error);
    complete = false;
  }
  try {
    const { storage: disks } = await client.storage.listStorage({ deviceId }, options);
    options.signal.throwIfAborted();
    if (disks.length === 0) empty(storage, "No HDDs reported by the device.");
    for (const disk of disks) {
      const card = element("article");
      card.className = "disk";
      card.setAttribute("aria-label", `HDD ${disk.id}`);
      card.append(element("h3", `HDD ${disk.id}`), fields([
        ["Internal flag (raw)", value(disk.internalFlag)], ["Mount status (raw)", value(disk.mountStatus)],
        ["Register flag (raw)", value(disk.registerFlag)],
      ]));
      storage.append(card);
      try {
        const { storage: info } = await client.storage.getStorageInfo({ deviceId, storageId: disk.id }, options);
        options.signal.throwIfAborted();
        if (!info) throw new Error("Missing storage information");
        infos.push(info);
        card.append(fields([["Name", info.name ?? "Unknown"], ["Total", bytes(info.totalBytes)], ["Used", bytes(info.usedBytes)], ["Free", bytes(info.freeBytes)]]));
      } catch (error) {
        options.signal.throwIfAborted();
        showError(card, error);
        complete = false;
      }
    }
  } catch (error) {
    options.signal.throwIfAborted();
    showError(storage, error);
    complete = false;
  }
  return { name, infos, complete };
}
