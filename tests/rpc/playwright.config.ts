import { defineConfig } from "@playwright/test";
import { apiPort, devPort, previewPort, bunPort } from "./ports";

export default defineConfig({
  testDir: ".",
  testMatch: "*.spec.ts",
  testIgnore: ["reservation-write.spec.ts", "multi-device.spec.ts"],
  workers: 1,
  use: { baseURL: `http://127.0.0.1:${devPort}`, browserName: "chromium" },
  webServer: [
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
      timeout: 120_000,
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
    {
      command: `bun run --no-env-file build && bun run --no-env-file preview --port ${previewPort}`,
      env: {
        NASNE_API_WRITE_TOKEN: "",
        NASNE_API_ORIGIN: `http://127.0.0.1:${apiPort}`,
        NASNE_API_TOKEN: "synthetic-test-token-00000000000000",
      },
      cwd: "../..",
      url: `http://127.0.0.1:${previewPort}`,
      timeout: 30_000,
    },
    {
      command: "bun run --no-env-file start",
      env: {
        NASNE_API_WRITE_TOKEN: "",
        NASNE_API_ORIGIN: `http://127.0.0.1:${apiPort}`,
        NASNE_API_TOKEN: "synthetic-test-token-00000000000000",
        NASNE_WEB_PORT: String(bunPort),
        NASNE_WEB_HOST: "127.0.0.1",
      },
      cwd: "../..",
      url: `http://127.0.0.1:${bunPort}`,
      timeout: 30_000,
    },
  ],
});
