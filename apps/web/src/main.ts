import { Code, ConnectError, createNasneClient, type Storage } from "@nasne-kit/api-client";
import "./style.css";

const client = createNasneClient(window.location.origin);
const refresh = document.querySelector<HTMLButtonElement>("#refresh")!;
const status = document.querySelector<HTMLElement>("#status")!;
const device = document.querySelector<HTMLElement>("#device")!;
const storage = document.querySelector<HTMLElement>("#storage")!;
const updated = document.querySelector<HTMLElement>("#updated")!;
const results = document.querySelector<HTMLElement>("#results")!;
const number = new Intl.NumberFormat("en-US");

function element<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  return node;
}

function fields(entries: [string, string][]) {
  const list = element("dl");
  for (const [label, value] of entries) {
    const row = element("div");
    row.append(element("dt", label), element("dd", value));
    list.append(row);
  }
  return list;
}

function value(input: bigint | number | undefined) {
  return input === undefined ? "Unknown" : input.toString();
}

function bytes(input: bigint | undefined) {
  return input === undefined ? "Unknown" : `${number.format(input)} bytes`;
}

function showError(container: HTMLElement, error: unknown) {
  const message = error instanceof ConnectError
    ? error.code === Code.Unauthenticated
      ? "Authentication failed. Check NASNE_API_TOKEN on the API and Web servers."
      : `Read failed (${Code[error.code]}). Check the API and device, then refresh.`
    : "Unable to read data. Check the local servers, then refresh.";
  const text = element("p", message);
  text.className = "error";
  text.setAttribute("role", "alert");
  container.append(text);
}

async function loadDisk(deviceId: string, disk: Storage) {
  const card = element("article");
  card.className = "disk";
  card.setAttribute("aria-label", `HDD ${disk.id}`);
  card.append(element("h3", `HDD ${disk.id}`), fields([
    ["Internal flag (raw)", value(disk.internalFlag)],
    ["Mount status (raw)", value(disk.mountStatus)],
    ["Register flag (raw)", value(disk.registerFlag)],
  ]));
  storage.append(card);
  try {
    const { storage: info } = await client.storage.getStorageInfo({ deviceId, storageId: disk.id });
    if (!info) throw new Error("Missing storage information");
    card.append(fields([
      ["Name", info.name ?? "Unknown"],
      ["Total", bytes(info.totalBytes)],
      ["Used", bytes(info.usedBytes)],
      ["Free", bytes(info.freeBytes)],
    ]));
  } catch (error) {
    showError(card, error);
    return false;
  }
  return true;
}

async function load() {
  refresh.disabled = true;
  results.setAttribute("aria-busy", "true");
  status.textContent = "Reading device and storage…";
  updated.textContent = "";
  device.replaceChildren();
  storage.replaceChildren();
  let complete = true;
  try {
    const { devices } = await client.device.listDevices({});
    if (devices.length === 0) {
      device.append(element("p", "No devices configured."));
      storage.append(element("p", "No storage to display."));
      status.textContent = "No devices configured.";
      return;
    }
    // The API currently configures one device. Discover its ID instead of assuming it.
    const deviceId = devices[0].id;
    device.append(fields([["Device ID", deviceId]]));
    try {
      const result = await client.device.getDeviceStatus({ deviceId });
      device.append(fields([
        ["Name", result.name],
        ["Tuning status (raw)", value(result.tuningStatus?.status)],
        ["Network ID", value(result.tuningStatus?.networkId)],
        ["Transport stream ID", value(result.tuningStatus?.transportStreamId)],
        ["Service ID", value(result.tuningStatus?.serviceId)],
      ]));
    } catch (error) {
      showError(device, error);
      complete = false;
    }
    try {
      const { storage: disks } = await client.storage.listStorage({ deviceId });
      if (disks.length === 0) storage.append(element("p", "No HDDs reported by the device."));
      // Read sequentially to respect the API admission limit and device request queue.
      for (const disk of disks) {
        if (!await loadDisk(deviceId, disk)) complete = false;
      }
    } catch (error) {
      showError(storage, error);
      complete = false;
    }
    status.textContent = complete ? "All reads completed." : "Some reads failed. Refresh to try again.";
    if (complete) updated.textContent = `Last successful read: ${new Date().toLocaleTimeString()}`;
  } catch (error) {
    showError(device, error);
    storage.append(element("p", "Storage is unavailable until devices can be listed."));
    status.textContent = "Unable to list devices. Refresh to try again.";
  } finally {
    results.setAttribute("aria-busy", "false");
    refresh.disabled = false;
  }
}

refresh.addEventListener("click", () => { void load(); });
void load();
