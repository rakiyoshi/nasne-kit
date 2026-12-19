import { createClient } from "@connectrpc/connect";
import { createConnectTransport } from "@connectrpc/connect-web";
import { ConnectivityService } from "./gen/nasne/v1/connectivity_pb";

import { DeviceService } from "./gen/nasne/v1/device_pb";
import { StorageService } from "./gen/nasne/v1/storage_pb";
import { ReservationService } from "./gen/nasne/v1/reservation_pb";
import { ProgramService } from "./gen/nasne/v1/program_pb";

export function createConnectivityClient(baseUrl: string) {
  return createClient(
    ConnectivityService,
    createConnectTransport({ baseUrl, defaultTimeoutMs: 5000, useBinaryFormat: true }),
  );
}

export * from "./gen/nasne/v1/device_pb";
export * from "./gen/nasne/v1/storage_pb";
export * from "./gen/nasne/v1/program_pb";
export * from "./gen/nasne/v1/reservation_pb";
export { Code, ConnectError } from "@connectrpc/connect";

// Omit the token for the local Web proxy; explicit credentials stay in memory.
export function createNasneClient(baseUrl: string, token?: string) {
  const transport = createConnectTransport({
    baseUrl,
    defaultTimeoutMs: 10_000,
    useBinaryFormat: true,
    interceptors: [(next) => async (request) => {
      if (token !== undefined) request.header.set("Authorization", `Bearer ${token}`);
      return next(request);
    }],
  });
  return {
    device: createClient(DeviceService, transport),
    storage: createClient(StorageService, transport),
    program: createClient(ProgramService, transport),
    reservation: createClient(ReservationService, transport),
  };
}
