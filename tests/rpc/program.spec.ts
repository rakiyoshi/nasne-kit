import { guideRequest, guideResponse } from "../../packages/api-client/tests/guide-fixture";
import { expect, test } from "@playwright/test";
import { reservationRequest, reservationResponse } from "../../packages/api-client/tests/reservation-fixture";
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

    test("shows missing programs and conflicts across reservation pages at the top of Overview", async ({ page }) => {
      let healthy = false;
      const offsets: number[] = [];
      await page.route("**/nasne.v1.ProgramService/ListReservations", route => {
        const request = reservationRequest(route.request().postDataBuffer()!);
        offsets.push(request.offset);
        const reservations = Array.from({ length: 66 }, (_, index) => ({
          id: String(index), title: index === 65 ? "<img src=x> Missing program" : `Reservation ${index}`,
          eventId: !healthy && (index === 0 || index === 65) ? 65536 : 123,
          conflictId: healthy ? 0n : index === 0 ? 2n : index === 64 ? 1n : index === 1 ? -1n : undefined,
        }));
        return route.fulfill({ contentType: "application/proto", body: reservationResponse({
          reservations: reservations.slice(request.offset, request.offset + request.pageSize), totalCount: 66,
          nextOffset: request.offset + request.pageSize < 66 ? request.offset + request.pageSize : undefined,
        }) });
      });
      await page.goto("/");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      expect(offsets).toEqual([0, 64]);
      const warnings = page.getByRole("region", { name: "Reservation warnings" });
      await expect(warnings).toBeVisible();
      await expect(warnings).toContainText("3 reservations need attention.");
      await expect(warnings.locator("article")).toHaveCount(3);
      await expect(warnings.getByText("Target program not found", { exact: true })).toHaveCount(2);
      await expect(warnings).toContainText("Reservation conflict (code 2)");
      await expect(warnings).toContainText("Reservation conflict (code 1)");
      await expect(warnings).not.toContainText("code -1");
      await expect(warnings.getByRole("button", { name: "Reservation: Reservation 0", exact: true })).toHaveAccessibleDescription("Target program not found. Reservation conflict (code 2)");
      await expect(warnings.locator("img")).toHaveCount(0);
      await expect(page.locator("#upcoming-reservations article")).toHaveCount(4);
      expect((await warnings.boundingBox())!.y).toBeLessThan((await page.locator(".stats").boundingBox())!.y);
      for (const width of [1440, 375, 320]) {
        await page.setViewportSize({ width, height: 900 });
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      }
      await warnings.getByRole("button", { name: "Reservation: <img src=x> Missing program", exact: true }).click();
      await expect(page.getByRole("dialog")).toContainText("Target program not found");
      await page.keyboard.press("Escape");
      healthy = true;
      await page.getByRole("button", { name: "Refresh" }).click();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(warnings).toBeHidden();
      await expect(page.locator("#warning-reservations")).toBeEmpty();
    });

    test("keeps partial warnings on page failure and clears stale warnings on refresh", async ({ page }) => {
      let mode = "partial";
      await page.route("**/nasne.v1.ProgramService/ListReservations", route => {
        const { offset } = reservationRequest(route.request().postDataBuffer()!);
        if (mode === "failed" || offset > 0) return route.fulfill({ status: 503, contentType: "application/json", body: '{"code":"unavailable","message":"private-detail"}' });
        return route.fulfill({ contentType: "application/proto", body: reservationResponse(mode === "empty" ? {} : {
          reservations: [{ id: "1", title: "Missing reservation", eventId: 65536 }], totalCount: 2, nextOffset: 1,
        }) });
      });
      await page.goto("/");
      await expect(page.getByRole("status")).toContainText("Some reads failed");
      const warnings = page.getByRole("region", { name: "Reservation warnings" });
      await expect(warnings).toContainText("Target program not found");
      await expect(warnings).toContainText("Reservation check incomplete");
      await expect(warnings).not.toContainText("private-detail");
      await expect(page.locator("#updated")).toBeEmpty();
      mode = "failed";
      await page.getByRole("button", { name: "Refresh" }).click();
      await expect(page.getByRole("status")).toContainText("Some reads failed");
      await expect(warnings).toContainText("Reservation warnings could not be checked.");
      await expect(warnings).not.toContainText("Missing reservation");
      mode = "empty";
      await page.getByRole("button", { name: "Refresh" }).click();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(warnings).toBeHidden();
    });

    test("bounds Overview reservation checks and reports incomplete results", async ({ page }) => {
      let reads = 0;
      await page.route("**/nasne.v1.ProgramService/ListReservations", route => {
        const { offset } = reservationRequest(route.request().postDataBuffer()!);
        reads++;
        return route.fulfill({ contentType: "application/proto", body: reservationResponse({
          reservations: [{ id: String(offset), eventId: 123 }], totalCount: 1000, nextOffset: offset + 1,
        }) });
      });
      await page.goto("/");
      await expect(page.getByRole("status")).toContainText("Some reads failed");
      expect(reads).toBe(16);
      await expect(page.getByRole("region", { name: "Reservation warnings" })).toContainText("Reservation check incomplete");
      await expect(page.locator("#updated")).toBeEmpty();
    });

    test("searches and filters the current recording page, preserves IDs and zero duration, and pages safely", async ({ page }) => {
      await page.goto("/#library");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator("#recordings article")).toHaveCount(32);
      await page.getByRole("searchbox", { name: "Search loaded recordings" }).fill("after hours");
      await expect(page.locator("#recordings article")).toHaveCount(1);
      await page.getByRole("button", { name: "Recording: After hours in Tokyo", exact: true }).click();
      await expect(page.getByRole("dialog")).toContainText("18446744073709551614");
      await expect(page.getByRole("dialog").getByText("0 sec", { exact: true })).toBeVisible();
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
      // The mock guide covers the real JST day onward, so pin 13:30 JST on that day.
      const jstToday = new Date(Date.now() + 9 * 3600 * 1000).toISOString().slice(0, 10);
      await page.clock.install({ time: new Date(jstToday + "T04:30:00Z") });
      await page.goto("/#guide");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator(".timeline-channel")).toHaveCount(2);
      await expect(page.locator(".timeline-program")).toHaveCount(48);
      await expect(page.locator("#guide-hour")).toHaveCount(0);
      await expect(page.locator(".timeline-axis > span")).toHaveCount(24);
      const schedule = page.getByRole("region", { name: "Program schedule, scroll to explore channels and times" });
      expect(await schedule.evaluate(node => node.scrollTop)).toBeGreaterThan(0);
      await page.getByRole("button", { name: "Program: Guide program 23 1", exact: true }).scrollIntoViewIfNeeded();
      await expect(page.getByRole("button", { name: "Program: Guide program 23 1", exact: true })).toBeInViewport();
      await page.getByRole("button", { name: "Program: Guide program 00 1", exact: true }).scrollIntoViewIfNeeded();
      await expect(page.getByRole("button", { name: "Program: Guide program 00 1", exact: true })).toBeInViewport();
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
      expect(await marker.evaluate(node => parseFloat(node.style.top))).toBeCloseTo(56.25, 2);
      await page.clock.fastForward(60_000);
      await expect(marker).toContainText("Now 13:31");
      expect(await marker.evaluate(node => parseFloat(node.style.top))).toBeCloseTo(56.3194, 2);
      await page.locator(".timeline-program").first().click();
      await expect(page.getByRole("dialog")).toContainText("Synthetic guide description.");
      await expect(page.getByRole("dialog").getByText("1 hr", { exact: true })).toBeVisible();
      await page.keyboard.press("Escape");
      await page.getByLabel("Search this day").fill("missing-program");
      await expect(page.locator(".timeline-program")).toHaveCount(0);
      await expect(page.locator("#guide-grid")).toContainText("No programs match this day's search.");
      await expect(page.locator(".timeline-body")).toHaveCount(0);
      await page.getByLabel("Search this day").fill("");
      await page.getByRole("combobox", { name: "Broadcast", exact: true }).selectOption("4");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator(".timeline-program")).toHaveCount(48);
      const day = await page.getByLabel("Date · JST", { exact: true }).inputValue();
      const next = new Date(day + "T12:00:00Z"); next.setUTCDate(next.getUTCDate() + 1);
      await page.getByLabel("Date · JST", { exact: true }).fill(next.toISOString().slice(0, 10));
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator(".timeline-program")).toHaveCount(48);
      await expect(marker).toBeHidden();
      await page.setViewportSize({ width: 375, height: 812 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      expect(await page.locator(".guide-scroll").evaluate(node => node.scrollWidth > node.clientWidth)).toBe(true);
    });

    test("combines guide windows, deduplicates boundary programs, and reports truncation", async ({ page }) => {
      const starts: bigint[] = [];
      await page.route("**/nasne.v1.ProgramService/GetProgramGuide", route => {
        const request = guideRequest(route.request().postDataBuffer()!);
        const start = request.startTime!;
        starts.push(start);
        expect(request.endTime! - start).toBe(14400n);
        const channel = { networkId: 1, transportStreamId: 1, serviceId: 1, name: "Test channel" };
        const programs = [
          { ...channel, id: `program-${start}`, title: `Window ${starts.length}`, startTime: start + 3600n, durationSeconds: 1800 },
          { ...channel, id: "unknown", title: "Unknown time" },
        ];
        if (starts.length <= 2) programs.push({ ...channel, id: "boundary", title: "Across boundary", startTime: starts[0]! + 12600n, durationSeconds: 3600 });
        return route.fulfill({ contentType: "application/proto", body: guideResponse({
          channels: [channel], programs, truncated: starts.length === 2,
        }) });
      });
      await page.goto("/#guide");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      expect(starts).toHaveLength(6);
      expect(starts.map(start => start - starts[0]!)).toEqual([0n, 14400n, 28800n, 43200n, 57600n, 72000n]);
      await expect(page.locator(".timeline-program")).toHaveCount(7);
      await expect(page.getByRole("button", { name: "Program: Across boundary", exact: true })).toHaveCount(1);
      await expect(page.locator("#guide-unknown article")).toHaveCount(1);
      await expect(page.locator("#guide-notice")).toContainText("Some programs in this day are omitted");
      await page.getByRole("button", { name: "Program: Window 6", exact: true }).scrollIntoViewIfNeeded();
      await expect(page.getByRole("button", { name: "Program: Window 6", exact: true })).toBeInViewport();
    });

    test("hides empty and untitled guide columns while keeping mixed schedules", async ({ page }) => {
      let mode = "mixed";
      let window = 0;
      const channels = [1, 2, 3, 4].map(serviceId => ({
        networkId: 1, transportStreamId: 1, serviceId, name: "Shared station", channelNumber: serviceId,
      }));
      await page.route("**/nasne.v1.ProgramService/GetProgramGuide", route => {
        const { startTime } = guideRequest(route.request().postDataBuffer()!);
        const index = window++ % 6;
        const blankTitles = [undefined, "", " \t　", "\ue0fe", "🈑", "[字]"];
        const programs = channels.slice(0, 3).map(channel => ({
          ...channel, id: `${channel.serviceId}-${startTime}`,
          title: mode === "untitled" || channel.serviceId === 2 || (channel.serviceId === 3 && index < 5)
            ? blankTitles[index] : `Named program ${channel.serviceId}`,
          startTime, durationSeconds: 3600,
        }));
        return route.fulfill({ contentType: "application/proto", body: guideResponse({
          channels, programs: mode === "empty" ? [] : programs,
        }) });
      });
      await page.goto("/#guide");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator(".timeline-channel small")).toHaveText(["1", "3"]);
      await expect(page.locator(".timeline-track").nth(1).locator(".timeline-program")).toHaveCount(6);
      await expect(page.locator("#guide-grid")).not.toContainText("No programs reported for this day.");
      await page.getByLabel("Search this day").fill("Shared station");
      await expect(page.locator(".timeline-channel small")).toHaveText(["1", "3"]);
      await page.getByLabel("Search this day").fill("Named program 3");
      await expect(page.locator(".timeline-channel small")).toHaveText(["3"]);
      await expect(page.locator(".timeline-program strong")).toHaveText(["Named program 3"]);
      await page.getByLabel("Search this day").fill("");
      mode = "untitled";
      await page.getByRole("button", { name: "Refresh", exact: true }).click();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator(".timeline-channel")).toHaveCount(0);
      await expect(page.locator("#guide-grid")).toHaveText("No programs reported for this day.");
      mode = "empty";
      await page.getByRole("button", { name: "Refresh", exact: true }).click();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator(".timeline-channel")).toHaveCount(0);
      await expect(page.locator("#guide-grid")).toHaveText("No programs reported for this day.");
      mode = "mixed";
      await page.getByRole("button", { name: "Refresh", exact: true }).click();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator(".timeline-channel small")).toHaveText(["1", "3"]);
    });

    test("clears an incomplete guide day and recovers on refresh", async ({ page }) => {
      let reads = 0;
      await page.route("**/nasne.v1.ProgramService/GetProgramGuide", route => {
        if (++reads === 2) return route.fulfill({ status: 503, contentType: "application/json", body: '{"code":"unavailable","message":"unavailable"}' });
        return route.continue();
      });
      await page.goto("/#guide");
      await expect(page.getByRole("status")).toContainText("Some reads failed");
      expect(reads).toBe(2);
      await expect(page.locator(".timeline-program")).toHaveCount(0);
      await expect(page.locator("#updated")).toBeEmpty();
      await page.unrouteAll();
      await page.getByRole("button", { name: "Refresh", exact: true }).click();
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator(".timeline-program")).toHaveCount(48);
      await expect(page.locator("#guide-notice")).toBeEmpty();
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
