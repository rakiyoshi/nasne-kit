import { defineConfig } from "@playwright/test";
import { mockServers } from "./mock-servers";
import { apiPort, devPort, previewPort, bunPort } from "./ports";

export default defineConfig({
  testDir: ".",
  testMatch: "*.spec.ts",
  testIgnore: ["reservation-write.spec.ts", "multi-device.spec.ts"],
  workers: 1,
  use: { baseURL: `http://127.0.0.1:${devPort}`, browserName: "chromium" },
  webServer: [
    ...mockServers,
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
