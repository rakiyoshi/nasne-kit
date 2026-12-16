import { createClient } from "@connectrpc/connect";
import { createConnectTransport } from "@connectrpc/connect-web";
import { ConnectivityService } from "./gen/nasne/v1/connectivity_pb";

export function createConnectivityClient(baseUrl: string) {
  return createClient(
    ConnectivityService,
    createConnectTransport({ baseUrl, defaultTimeoutMs: 5000, useBinaryFormat: true }),
  );
}
