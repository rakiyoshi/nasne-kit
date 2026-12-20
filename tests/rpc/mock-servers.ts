import type { PlaywrightTestConfig } from "@playwright/test";
import { apiPort, devPort } from "./ports";

export const mockServers: Extract<PlaywrightTestConfig["webServer"], unknown[]> = [
  {
    command: "node tests/rpc/mock-nasne.mjs",
    cwd: "../..",
    port: 64211,
    timeout: 30_000,
  },
  {
    command: "cargo run --locked -p nasne-api",
    env: {
      NASNE_API_BIND: `127.0.0.1:${apiPort}`,
      NASNE_DEVICE_ID: "synthetic",
      NASNE_API_WRITE_TOKEN: "",
      NASNE_SCHEDULE_ORIGIN: "http://127.0.0.1:64211",
      NASNE_ORIGIN: "http://127.0.0.1:64211",
      NASNE_MEDIA_ORIGIN: "http://127.0.0.1:64211",
      NASNE_API_TOKEN: "synthetic-test-token-00000000000000",
    },
    cwd: "../..",
    port: apiPort,
    timeout: 300_000,
  },
  {
    command: `bun run --no-env-file dev --port ${devPort}`,
    env: {
      NASNE_API_WRITE_TOKEN: "",
      NASNE_API_ORIGIN: `http://127.0.0.1:${apiPort}`,
      NASNE_API_TOKEN: "synthetic-test-token-00000000000000",
    },
    cwd: "../..",
    url: `http://127.0.0.1:${devPort}`,
    timeout: 30_000,
  },
];
