import { defineConfig } from "@playwright/test";
import base from "./playwright.config";
import { apiPort } from "./ports";

// Two configured devices: the synthetic mock and a closed loopback port.
export const devices = JSON.stringify([
  { id: "synthetic", origin: "http://127.0.0.1:64211", media_origin: "http://127.0.0.1:64211", schedule_origin: "http://127.0.0.1:64211" },
  { id: "offline", origin: "http://127.0.0.1:9" },
]);
const servers = Array.isArray(base.webServer) ? base.webServer : [base.webServer!];
export default defineConfig({
  ...base,
  testMatch: "multi-device.spec.ts",
  testIgnore: [],
  webServer: servers.map(server => server.port !== apiPort ? server : {
    ...server,
    env: { ...server.env, NASNE_DEVICES: devices, NASNE_DEVICE_ID: "", NASNE_ORIGIN: "", NASNE_MEDIA_ORIGIN: "", NASNE_SCHEDULE_ORIGIN: "" },
  }),
});
