export const readMethods = new Set([
  "/nasne.v1.DeviceService/ListDevices",
  "/nasne.v1.DeviceService/GetDeviceStatus",
  "/nasne.v1.StorageService/ListStorage",
  "/nasne.v1.StorageService/GetStorageInfo",
  "/nasne.v1.ProgramService/ListChannels",
  "/nasne.v1.ProgramService/ListRecordings",
  "/nasne.v1.ProgramService/ListReservations",
  "/nasne.v1.ProgramService/GetProgramGuide",
]);

export const writeMethods = new Set([
  "/nasne.v1.ReservationService/CreateReservation",
  "/nasne.v1.ReservationService/CancelReservation",
]);

export function httpOrigin(value: string | undefined, name: string) {
  try {
    const origin = new URL(value ?? "");
    if (!["http:", "https:"].includes(origin.protocol) || origin.username || origin.password ||
        origin.pathname !== "/" || origin.search || origin.hash) throw new Error();
    return origin.origin;
  } catch {
    throw new Error(`${name} must be an HTTP(S) origin without credentials, path, query, or fragment`);
  }
}

export function webConfig(env: Record<string, string | undefined>) {
  const origin = httpOrigin(env.NASNE_API_ORIGIN, "NASNE_API_ORIGIN");
  const token = env.NASNE_API_TOKEN ?? "";
  if (!/^[A-Za-z0-9._~+/=-]{32,128}$/.test(token)) {
    throw new Error("NASNE_API_TOKEN must contain 32-128 bearer-token characters");
  }
  const writeToken = env.NASNE_API_WRITE_TOKEN || undefined;
  if (writeToken !== undefined && (!/^[A-Za-z0-9._~+/=-]{32,128}$/.test(writeToken) || writeToken === token)) {
    throw new Error("NASNE_API_WRITE_TOKEN must be a distinct 32-128 character bearer token");
  }
  return { origin, token, writeToken };
}

export function rpcStatus(method: string, path: string, headers: Headers, origin: string) {
  const site = headers.get("sec-fetch-site");
  if (headers.get("host") !== new URL(origin).host ||
      (headers.has("origin") && headers.get("origin") !== origin) ||
      (site !== null && site !== "same-origin" && site !== "none")) return 403;
  if (writeMethods.has(path) && headers.get("origin") !== origin) return 403;
  if (method !== "POST" || (!writeMethods.has(path) && !readMethods.has(path) && path !== "/nasne.v1.ConnectivityService/Echo")) return 404;
  return 0;
}
