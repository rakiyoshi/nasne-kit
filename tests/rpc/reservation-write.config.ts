import { defineConfig } from "@playwright/test";
import base from "./playwright.config";
export const writeToken = "synthetic-write-token-0000000000000000";
const servers = Array.isArray(base.webServer) ? base.webServer : [base.webServer!];
export default defineConfig({
  ...base,
  testMatch: "reservation-write.spec.ts",
  testIgnore: [],
  webServer: servers.map(server => ({ ...server, env: { ...server.env, NASNE_API_WRITE_TOKEN: writeToken } })),
});
