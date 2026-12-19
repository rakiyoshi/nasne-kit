import { expect, test } from "@playwright/test";
import { devPort, previewPort, bunPort } from "./ports";

for (const port of [devPort, previewPort, bunPort]) {
  test.describe(port === devPort ? "Web development server" : port === previewPort ? "Built Web preview" : "Bun Web server", () => {
    test.use({ baseURL: `http://127.0.0.1:${port}` });

    if (port === bunPort) {
      test("redirects localhost to the allowed origin before reading devices", async ({ page }) => {
        await page.goto(`http://localhost:${port}/?preview=1#devices`);
        await expect(page).toHaveURL(`http://127.0.0.1:${port}/?preview=1#devices`);
        await expect(page.getByRole("status")).toHaveText("All reads completed.");
      });
    }

    test("shows live status and GB capacities without browser credentials", async ({ page }) => {
      const requests: string[] = [];
      page.on("request", (request) => {
        if (request.url().includes("/nasne.v1.")) {
          expect(request.headers()["authorization"]).toBeUndefined();
          requests.push(request.url());
        }
      });
      await page.goto("/#devices");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      const device = page.getByRole("region", { name: "Device", exact: true });
      await expect(device).toContainText("synthetic");
      await expect(device).toContainText("Synthetic nasne");
      await expect(page.getByRole("combobox", { name: "Device" })).toBeHidden();
      await expect(device.locator("dd")).toContainText(["synthetic", "Synthetic nasne", "987", "1", "2", "3"]);
      const zero = page.getByRole("article", { name: "HDD 0", exact: true });
      await expect(zero).toContainText("0.00 GB");
      await expect(zero.locator("dd")).toContainText(["1", "1", "1", "Unknown", "Unknown", "0.00 GB", "Unknown"]);
      await expect(page.getByRole("article", { name: "HDD 7", exact: true })).toContainText("18,446,744,073.71 GB");
      await expect(page.locator("#updated")).toContainText("Last successful read:");
      expect(requests).toHaveLength(5);
      await page.getByRole("button", { name: "Refresh" }).click();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      expect(requests).toHaveLength(10);
      const browserData = await page.evaluate(() => JSON.stringify({
        html: document.documentElement.outerHTML,
        local: { ...localStorage }, session: { ...sessionStorage }, cookies: document.cookie,
      }));
      expect(browserData).not.toContain("synthetic-test-token");
      expect(browserData).not.toContain("127.0.0.1:8080");
      await page.setViewportSize({ width: 375, height: 812 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    });

    test("clears previous data on failure and recovers on manual refresh", async ({ page }) => {
      await page.goto("/#devices");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await page.route("**/nasne.v1.*/**", (route) => route.abort());
      await page.getByRole("button", { name: "Refresh" }).click();
      await expect(page.getByRole("status")).toContainText("Unable to list devices");
      await expect(page.getByRole("alert")).toBeVisible();
      await expect(page.getByText("Synthetic nasne", { exact: true })).toHaveCount(0);
      await expect(page.getByRole("article")).toHaveCount(0);
      await expect(page.locator("#updated")).toBeEmpty();
      await expect(page.getByRole("button", { name: "Refresh" })).toBeEnabled();
      await page.unrouteAll();
      await page.getByRole("button", { name: "Refresh" }).click();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.getByRole("alert")).toHaveCount(0);
    });

    test("reports authentication failures without reflecting server messages", async ({ page }) => {
      await page.route("**/nasne.v1.DeviceService/ListDevices", (route) => route.fulfill({
        status: 401, contentType: "application/json",
        body: JSON.stringify({ code: "unauthenticated", message: "private-upstream-detail" }),
      }));
      await page.goto("/#devices");
      await expect(page.getByRole("alert")).toContainText("Authentication failed");
      await expect(page.locator("body")).not.toContainText("private-upstream-detail");
      await expect(page.getByRole("button", { name: "Refresh" })).toBeEnabled();
    });

    test("keeps successful sections when status or one HDD fails", async ({ page }) => {
      await page.route("**/nasne.v1.DeviceService/GetDeviceStatus", (route) => route.fulfill({
        status: 503, contentType: "application/json", body: '{"code":"unavailable"}',
      }));
      let diskReads = 0;
      await page.route("**/nasne.v1.StorageService/GetStorageInfo", (route) => {
        if (++diskReads === 1) return route.fulfill({
          status: 504, contentType: "application/json", body: '{"code":"deadline_exceeded"}',
        });
        return route.continue();
      });
      await page.goto("/#devices");
      await expect(page.getByRole("status")).toContainText("Some reads failed");
      await expect(page.getByRole("alert")).toHaveCount(2);
      await expect(page.getByRole("article", { name: "HDD 0", exact: true })).toContainText("DeadlineExceeded");
      await expect(page.getByRole("article", { name: "HDD 7", exact: true })).toContainText("Synthetic HDD");
      await expect(page.locator("#updated")).toBeEmpty();
    });

    test("handles empty device and HDD lists", async ({ page }) => {
      await page.route("**/nasne.v1.DeviceService/ListDevices", (route) => route.fulfill({
        contentType: "application/proto", body: Buffer.alloc(0),
      }));
      await page.goto("/#devices");
      await expect(page.getByRole("status")).toHaveText("No devices configured.");
      await page.unrouteAll();
      await page.route("**/nasne.v1.StorageService/ListStorage", (route) => route.fulfill({
        contentType: "application/proto", body: Buffer.alloc(0),
      }));
      await page.getByRole("button", { name: "Refresh" }).click();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.getByText("No HDDs reported by the device.")).toBeVisible();
    });

    test("disables refresh while loading and renders names as text with missing status unknown", async ({ page }) => {
      let release!: () => void;
      const pending = new Promise<void>((resolve) => { release = resolve; });
      const name = '<img src=x onerror="alert(1)">';
      await page.route("**/nasne.v1.DeviceService/GetDeviceStatus", async (route) => {
        await pending;
        // A synthetic protobuf response containing only the name field (tag 2).
        await route.fulfill({ contentType: "application/proto", body: Buffer.concat([
          Buffer.from([0x12, Buffer.byteLength(name)]), Buffer.from(name),
        ]) });
      });
      await page.goto("/#devices");
      await expect(page.getByRole("button", { name: "Refresh" })).toBeDisabled();
      await expect(page.locator("#results")).toHaveAttribute("aria-busy", "true");
      release();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      const device = page.getByRole("region", { name: "Device", exact: true });
      await expect(device).toContainText(name);
      await expect(device.locator("img")).toHaveCount(0);
      await expect(device.locator("dd")).toContainText(["synthetic", name, "Unknown", "Unknown", "Unknown", "Unknown"]);
      await expect(page.getByRole("button", { name: "Refresh" })).toBeEnabled();
    });

    test("blocks cross-origin, altered-host, GET, and unknown RPC requests", async ({ request }) => {
      const path = "/nasne.v1.DeviceService/ListDevices";
      const headers = { "content-type": "application/json" };
      const blockedHeaders: Record<string, string>[] = [
        { origin: "https://untrusted.example" },
        { "sec-fetch-site": "cross-site" },
        { host: `localhost:${port}` },
      ];
      for (const extra of blockedHeaders) {
        const response = await request.post(path, { headers: { ...headers, ...extra }, data: {} });
        expect(response.status()).toBe(403);
      }
      expect((await request.get(path)).status()).toBe(404);
      expect((await request.post("/nasne.v1.DeviceService/Write", { headers, data: {} })).status()).toBe(404);
      const response = await request.post(path, { headers, data: {} });
      expect(response.status()).toBe(200);
      expect(response.headers()["cache-control"]).toBe("no-store");
    });
  });
}
