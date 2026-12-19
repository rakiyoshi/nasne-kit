import { expect, test } from "@playwright/test";
import { devPort, previewPort, bunPort } from "./ports";

for (const port of [devPort, previewPort, bunPort]) {
  test.describe(`Program browsing on port ${port}`, () => {
    test.use({ baseURL: `http://127.0.0.1:${port}` });

    test("shows real RPC totals, navigation and a responsive blue overview without thumbnails", async ({ page }) => {
      await page.goto("/");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator("#recording-total")).toHaveText("35");
      await expect(page.locator("#reservation-total")).toHaveText("5");
      await expect(page.locator("#recent-recordings article")).toHaveCount(4);
      await expect(page.locator("#storage-free")).toHaveText("Unknown");
      await expect(page.locator("main img")).toHaveCount(0);
      for (const width of [1440, 768, 375, 320]) {
        await page.setViewportSize({ width, height: 900 });
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      }
      await page.getByRole("navigation").getByRole("link", { name: "Reservations" }).click();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator("#reservation-list article")).toHaveCount(5);
      await page.getByRole("button", { name: "Reservation: Synthetic reservation 2", exact: true }).click();
      await expect(page.getByRole("dialog")).toContainText("987");
      await expect(page.getByRole("dialog")).toContainText("9007199254740994");
      await expect(page.getByRole("button", { name: /Reserve|Cancel reservation/ })).toHaveCount(0);
    });

    test("searches and filters the current recording page, preserves IDs and zero duration, and pages safely", async ({ page }) => {
      await page.goto("/#library");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator("#recordings article")).toHaveCount(32);
      await page.getByRole("searchbox", { name: "Search loaded recordings" }).fill("after hours");
      await expect(page.locator("#recordings article")).toHaveCount(1);
      await page.getByRole("button", { name: "Recording: After hours in Tokyo", exact: true }).click();
      await expect(page.getByRole("dialog")).toContainText("18446744073709551614");
      await expect(page.getByRole("dialog")).toContainText("0 seconds");
      await page.keyboard.press("Escape");
      await page.getByRole("searchbox", { name: "Search loaded recordings" }).fill("missing-program");
      await expect(page.locator("#recordings")).toContainText("No recordings match");
      await page.getByRole("searchbox", { name: "Search loaded recordings" }).fill("");
      await page.getByLabel("Filter recordings by genre").selectOption("8");
      await expect(page.locator("#recordings article")).toHaveCount(16);
      await page.getByLabel("Filter recordings by genre").selectOption("");
      await page.getByRole("button", { name: "Next", exact: true }).click();
      await expect(page.locator("#recording-page")).toHaveText("33–35 of 35");
      await expect(page.locator("#recordings article")).toHaveCount(3);
      await expect(page.locator("#recordings")).toContainText('<img src=x onerror="alert(1)">');
      await expect(page.locator("#recordings img")).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Next", exact: true })).toBeDisabled();
      await page.getByRole("button", { name: "Previous", exact: true }).click();
      await expect(page.locator("#recording-page")).toHaveText("1–32 of 35");
    });

    test("reads the binary guide, changes dates and bands, filters and opens program details", async ({ page }) => {
      await page.clock.install({ time: new Date("2026-12-19T04:30:00Z") });
      await page.goto("/#guide");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator(".timeline-channel")).toHaveCount(2);
      await expect(page.locator(".timeline-program")).toHaveCount(8);
      const tracks = page.locator(".timeline-track");
      const firstTrack = await tracks.nth(0).boundingBox();
      const secondTrack = await tracks.nth(1).boundingBox();
      expect(secondTrack!.x).toBeGreaterThan(firstTrack!.x);
      expect(secondTrack!.y).toBe(firstTrack!.y);
      const tiles = tracks.first().locator(".timeline-program");
      const firstTile = await tiles.nth(0).boundingBox();
      const secondTile = await tiles.nth(1).boundingBox();
      expect(secondTile!.y).toBeGreaterThan(firstTile!.y);
      const marker = page.locator("#guide-now");
      await expect(marker).toBeVisible();
      await expect(marker).toContainText("Now 13:30");
      expect(await marker.evaluate(node => parseFloat(node.style.top))).toBeCloseTo(37.5, 1);
      await page.clock.fastForward(60_000);
      await expect(marker).toContainText("Now 13:31");
      expect(await marker.evaluate(node => parseFloat(node.style.top))).toBeCloseTo(37.9167, 1);
      await page.locator(".timeline-program").first().click();
      await expect(page.getByRole("dialog")).toContainText("Synthetic guide description.");
      await expect(page.getByRole("dialog")).toContainText("3600 seconds");
      await page.keyboard.press("Escape");
      await page.getByLabel("Search this time window").fill("missing-program");
      await expect(page.locator(".timeline-program")).toHaveCount(0);
      await expect(page.locator("#guide-grid")).toContainText("No programs match this window's search.");
      await expect(page.locator(".timeline-body")).toHaveCount(0);
      await page.getByLabel("Search this time window").fill("");
      await page.getByRole("combobox", { name: "Broadcast", exact: true }).selectOption("4");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator(".timeline-program")).toHaveCount(8);
      const day = await page.getByLabel("Date · JST", { exact: true }).inputValue();
      const next = new Date(day + "T12:00:00Z"); next.setUTCDate(next.getUTCDate() + 1);
      await page.getByLabel("Date · JST", { exact: true }).fill(next.toISOString().slice(0, 10));
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator(".timeline-program")).toHaveCount(8);
      await expect(marker).toBeHidden();
      await page.setViewportSize({ width: 375, height: 812 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      expect(await page.locator(".guide-scroll").evaluate(node => node.scrollWidth > node.clientWidth)).toBe(true);
    });

    test("clears failed catalog data and recovers without retaining an error", async ({ page }) => {
      await page.goto("/#library");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await page.route("**/nasne.v1.ProgramService/ListRecordings", route => route.fulfill({status: 503, contentType: "application/json", body: '{"code":"unavailable","message":"private-upstream-detail"}'}));
      await page.getByRole("button", { name: "Refresh" }).click();
      await expect(page.getByRole("status")).toContainText("Some reads failed");
      await expect(page.locator("#recordings article")).toHaveCount(0);
      await expect(page.locator("#updated")).toBeEmpty();
      await expect(page.getByRole("alert")).not.toContainText("private-upstream-detail");
      await page.unrouteAll();
      await page.getByRole("button", { name: "Refresh" }).click();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.getByRole("alert")).toHaveCount(0);
      await expect(page.locator("#recordings article")).toHaveCount(32);
    });

    test("hides caption marks and renders other broadcast marks in search and details", async ({ page }) => {
      await page.goto("/#library");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await page.getByRole("button", { name: "Next", exact: true }).click();
      await expect(page.locator("#recording-page")).toHaveText("33–35 of 35");
      await page.getByRole("searchbox", { name: "Search loaded recordings" }).fill("[解]");
      const recording = page.getByRole("button", { name: "Recording: Synthetic recording 34", exact: true });
      await expect(recording).toBeVisible();
      await expect(page.locator("#recordings")).not.toContainText("[字]");
      await expect(page.locator("#recordings")).not.toContainText("\ue0fe");
      await recording.click();
      await expect(page.locator("#detail-title")).toHaveText("Synthetic recording 34");
      await expect(page.locator("#detail-description")).toHaveText("Synthetic[解] <img src=x>");
      await expect(page.locator("#detail img")).toHaveCount(0);
    });
  });
}
