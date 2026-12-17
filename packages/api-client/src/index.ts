import { createClient } from "@connectrpc/connect";
import { createConnectTransport } from "@connectrpc/connect-web";
import { ConnectivityService } from "./gen/nasne/v1/connectivity_pb";

import { DeviceService } from "./gen/nasne/v1/device_pb";
import { StorageService } from "./gen/nasne/v1/storage_pb";

export function createConnectivityClient(baseUrl: string) {
  return createClient(
    ConnectivityService,
    createConnectTransport({ baseUrl, defaultTimeoutMs: 5000, useBinaryFormat: true }),
  );
}

export * from "./gen/nasne/v1/device_pb";
export * from "./gen/nasne/v1/storage_pb";

// Keep credentials in memory; callers own token input and lifetime.
export function createNasneClient(baseUrl: string, token: string) {
  const transport = createConnectTransport({
    baseUrl,
    defaultTimeoutMs: 10_000,
    useBinaryFormat: true,
    interceptors: [(next) => async (request) => {
      request.header.set("Authorization", `Bearer ${token}`);
      return next(request);
    }],
  });
  return {
    device: createClient(DeviceService, transport),
    storage: createClient(StorageService, transport),
  };
}
