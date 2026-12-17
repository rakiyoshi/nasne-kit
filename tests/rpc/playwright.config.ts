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
        NASNE_DEVICE_ID: "synthetic",
        NASNE_ORIGIN: "http://127.0.0.1:64211",
        NASNE_API_TOKEN: "synthetic-test-token-00000000000000",
      },
      cwd: "../..",
      port: 8080,
      timeout: 120_000,
    },
    {
      command: "bun run dev",
      cwd: "../..",
      url: "http://127.0.0.1:5173",
      timeout: 30_000,
    },
  ],
});
