import { defineConfig } from "@playwright/test";
import { mockServers } from "./mock-servers";
import { devPort } from "./ports";

export default defineConfig({
  testDir: ".",
  testMatch: "screenshots.ts",
  outputDir: "../../test-results/screenshots",
  reporter: [["list"], ["html", { outputFolder: "../../playwright-report/screenshots", open: "never" }]],
  workers: 1,
  webServer: mockServers,
  use: {
    baseURL: `http://127.0.0.1:${devPort}`,
    browserName: "chromium",
    locale: "en-US",
    timezoneId: "Asia/Tokyo",
  },
  projects: [
    { name: "desktop", use: { viewport: { width: 1440, height: 900 } } },
    { name: "mobile", use: { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true } },
  ],
});
