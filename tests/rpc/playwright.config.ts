import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  testMatch: "*.spec.ts",
  workers: 1,
  use: { baseURL: "http://127.0.0.1:5173", browserName: "chromium" },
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
        NASNE_API_BIND: "127.0.0.1:8080",
        NASNE_DEVICE_ID: "synthetic",
        NASNE_ORIGIN: "http://127.0.0.1:64211",
        NASNE_API_TOKEN: "synthetic-test-token-00000000000000",
      },
      cwd: "../..",
      port: 8080,
      timeout: 120_000,
    },
    {
      command: "bun run --no-env-file dev",
      env: {
        NASNE_API_ORIGIN: "http://127.0.0.1:8080",
        NASNE_API_TOKEN: "synthetic-test-token-00000000000000",
      },
      cwd: "../..",
      url: "http://127.0.0.1:5173",
      timeout: 30_000,
    },
    {
      command: "bun run --no-env-file build && bun run --no-env-file preview --port 5174",
      env: {
        NASNE_API_ORIGIN: "http://127.0.0.1:8080",
        NASNE_API_TOKEN: "synthetic-test-token-00000000000000",
      },
      cwd: "../..",
      url: "http://127.0.0.1:5174",
      timeout: 30_000,
    },
    {
      command: "bun run --no-env-file start",
      env: {
        NASNE_API_ORIGIN: "http://127.0.0.1:8080",
        NASNE_API_TOKEN: "synthetic-test-token-00000000000000",
        NASNE_WEB_PORT: "5175",
      },
      cwd: "../..",
      url: "http://127.0.0.1:5175",
      timeout: 30_000,
    },
  ],
});
