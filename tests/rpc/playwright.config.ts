import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  testMatch: "*.spec.ts",
  workers: 1,
  use: { baseURL: "http://127.0.0.1:5173", browserName: "chromium" },
  webServer: [
    {
      command: "cargo run --locked -p nasne-api",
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
