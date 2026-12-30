import { expect, test, type Page } from "@playwright/test";
import { withoutDevice, recordingsRequest, recordingsResponse, createReservationRequest, cancelReservationRequest, storageInfoResponse, devicesResponse } from "../../packages/api-client/tests/multi-device-fixture";
import { guideRequest, guideResponse } from "../../packages/api-client/tests/guide-fixture";

async function healthyDevices(page: Page) {
  await page.route("**/nasne.v1.DeviceService/ListDevices", async route => {
    const response = await route.fetch();
    await route.fulfill({ response, body: withoutDevice(await response.body(), "offline") });
  });
}

test("shows all device statuses and storage, including an offline device", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("nasne-kit.device", "offline"));
  await page.goto("/#devices");
  await expect(page.locator("#status")).toHaveText("Some reads failed. Refresh to try again.");
  await expect(page.locator("#device > article")).toHaveCount(3);
  await expect(page.locator("#storage > article")).toHaveCount(3);
  await expect(page.locator("#device > article").nth(0)).toContainText("Synthetic nasne");
  await expect(page.locator("#device > article").nth(1)).toContainText("Synthetic nasne");
  await expect(page.locator("#device > article").nth(2)).toContainText("offline");
  await expect(page.locator("#device > article").nth(2).getByRole("alert")).toBeVisible();
  await expect(page.locator("header").getByRole("combobox", { name: "Device", exact: true })).toHaveCount(0);
  await page.reload();
  await expect(page.locator("#status")).toContainText("Some reads failed");
  await expect(page.locator("#device > article").nth(0)).toContainText("Synthetic nasne");
});

test("merges recording pages without collapsing device-local IDs and keeps errors while filtering", async ({ page }) => {
  await page.goto("/#library");
  await expect(page.locator("#status")).toContainText("Some reads failed");
  await expect(page.locator("#recordings article")).toHaveCount(64);
  await expect(page.locator("#recordings").getByRole("alert")).toContainText("offline");
  await expect(page.locator("#recording-page")).toContainText("Some devices unavailable");
  const matches = page.getByRole("button", { name: "Recording: After hours in Tokyo", exact: true });
  await expect(matches).toHaveCount(2);
  await matches.nth(1).click();
  await expect(page.locator("#detail-fields")).toContainText("secondary");
  await page.getByRole("button", { name: "Close", exact: true }).click();
  await page.getByRole("searchbox").fill("missing-program");
  await expect(page.locator("#recordings article")).toHaveCount(0);
  await expect(page.locator("#recordings").getByRole("alert")).toContainText("offline");
  await page.getByRole("searchbox").fill("");
  await page.getByRole("button", { name: "Next", exact: true }).click();
  await expect(page.locator("#status")).toContainText("Some reads failed");
  await expect(page.locator("#recordings article")).toHaveCount(6);
  await expect(page.getByRole("button", { name: "Next", exact: true })).toBeDisabled();
  await page.getByRole("button", { name: "Previous", exact: true }).click();
  await expect(page.locator("#recordings article")).toHaveCount(64);
});

test("advances each device's own cursor, including IDs matching object properties", async ({ page }) => {
  await page.route("**/nasne.v1.DeviceService/ListDevices", route => route.fulfill({
    contentType: "application/proto", body: devicesResponse({ devices: [{ id: "__proto__" }, { id: "constructor" }] }),
  }));
  const offsets = new Map<string, number[]>();
  await page.route("**/nasne.v1.ProgramService/ListRecordings", route => {
    const { deviceId, offset } = recordingsRequest(route.request().postDataBuffer()!);
    offsets.set(deviceId, [...offsets.get(deviceId) ?? [], offset]);
    const totalCount = deviceId === "__proto__" ? 2 : 3;
    const count = deviceId === "__proto__" ? 1 : 2;
    const recordings = Array.from({ length: Math.min(count, totalCount - offset) }, (_, i) => ({ id: String(offset + i), title: `${deviceId} ${offset + i}` }));
    return route.fulfill({ contentType: "application/proto", body: recordingsResponse({
      recordings, totalCount, nextOffset: offset + recordings.length < totalCount ? offset + recordings.length : undefined,
    }) });
  });
  await page.goto("/#library");
  await expect(page.locator("#status")).toHaveText("All reads completed.");
  await expect(page.locator("#recording-page")).toHaveText("1–3 of 5");
  await page.getByRole("button", { name: "Next", exact: true }).click();
  await expect(page.locator("#recording-page")).toHaveText("4–5 of 5");
  expect(offsets.get("__proto__")).toEqual([0, 1]);
  expect(offsets.get("constructor")).toEqual([0, 2]);
  await expect(page.getByRole("button", { name: "Next", exact: true })).toBeDisabled();
});

test("aggregates overview totals and reservations across healthy devices", async ({ page }) => {
  await healthyDevices(page);
  await page.route("**/nasne.v1.StorageService/GetStorageInfo", route => route.fulfill({
    contentType: "application/proto", body: storageInfoResponse({ storage: { totalBytes: 100_000_000_000n, usedBytes: 40_000_000_000n, freeBytes: 60_000_000_000n } }),
  }));
  await page.goto("/");
  await expect(page.locator("#status")).toHaveText("All reads completed.");
  await expect(page.locator("#recording-total")).toHaveText("70");
  await expect(page.locator("#reservation-total")).toHaveText("10");
  await expect(page.locator("#storage-free")).toHaveText("240.00 GB");
  await expect(page.locator("#storage-summary")).toContainText("400.00 GB");
  await expect(page.getByRole("meter")).toHaveAttribute("aria-valuenow", "40");
  await expect(page.locator("#recent-recordings article")).toHaveCount(4);
  await expect(page.locator("#upcoming-reservations article")).toHaveCount(4);
  await page.getByRole("link", { name: "Reservations", exact: true }).click();
  await expect(page.locator("#reservation-list article")).toHaveCount(10);
  await expect(page.locator("#reservation-list")).toContainText("synthetic");
  await expect(page.locator("#reservation-list")).toContainText("secondary");
});

test("keeps available overview data without presenting partial totals as complete", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#status")).toContainText("Some reads failed");
  await expect(page.locator("#recording-total")).toHaveText("Unknown");
  await expect(page.locator("#reservation-total")).toHaveText("Unknown");
  await expect(page.locator("#storage-free")).toHaveText("Unknown");
  await expect(page.locator("#recent-recordings article")).toHaveCount(4);
  await expect(page.locator("#upcoming-reservations article")).toHaveCount(4);
  await expect(page.locator("#warnings-note")).toContainText("Reservation check incomplete");
});

test("deduplicates shared guides and sends create and cancel to the chosen device", async ({ page, request }) => {
  await request.post("http://127.0.0.1:64211/__test/reset", { data: {} });
  try {
    await page.goto("/#guide");
    await expect(page.locator("#status")).toContainText("Some reads failed");
    const date = page.getByLabel("Date · JST", { exact: true });
    const tomorrow = new Date(`${await date.inputValue()}T12:00:00Z`);
    tomorrow.setUTCDate(tomorrow.getUTCDate() + 1);
    await date.fill(tomorrow.toISOString().slice(0, 10));
    await expect(page.locator("#status")).toContainText("Some reads failed");
    await expect(page.locator(".timeline-channel")).toHaveCount(2);
    await expect(page.locator(".timeline-program")).toHaveCount(48);
    await page.getByRole("button", { name: "Program: Guide program 00 1", exact: true }).click();
    const target = page.getByRole("combobox", { name: "Recording device", exact: true });
    await expect(target.locator("option")).toHaveText(["synthetic", "secondary"]);
    await target.selectOption("secondary");
    await page.getByRole("button", { name: "Reserve program", exact: true }).click();
    await expect(page.locator("#confirm-device")).toHaveText("Device: secondary");
    const createRequest = page.waitForRequest("**/nasne.v1.ReservationService/CreateReservation");
    await page.getByRole("button", { name: "Create reservation", exact: true }).click();
    expect(createReservationRequest((await createRequest).postDataBuffer()!).deviceId).toBe("secondary");
    await expect(page.locator("#write-feedback")).toHaveText("Reservation created and confirmed.");
    await page.getByRole("link", { name: "Reservations", exact: true }).click();
    await expect(page.locator("#status")).toContainText("Some reads failed");
    await page.getByRole("button", { name: "Reservation: Guide program 00 1", exact: true }).nth(1).click();
    await expect(page.locator("#detail-fields")).toContainText("secondary");
    await expect(page.locator("#recording-device-field")).toBeHidden();
    await page.getByRole("button", { name: "Cancel reservation", exact: true }).click();
    await expect(page.locator("#confirm-device")).toHaveText("Device: secondary");
    const cancelRequest = page.waitForRequest("**/nasne.v1.ReservationService/CancelReservation");
    await page.locator("#confirm-reservation-action").click();
    expect(cancelReservationRequest((await cancelRequest).postDataBuffer()!).deviceId).toBe("secondary");
    await expect(page.locator("#write-feedback")).toHaveText("Reservation cancelled and confirmed.");
  } finally {
    await request.post("http://127.0.0.1:64211/__test/reset", { data: {} });
  }
});

test("unions distinct channels and limits recording choices to devices reporting the program", async ({ page }) => {
  await healthyDevices(page);
  await page.route("**/nasne.v1.ProgramService/GetProgramGuide", route => {
    const { deviceId, startTime } = guideRequest(route.request().postDataBuffer()!);
    const channel = { broadcastingType: 2, networkId: 1, transportStreamId: 1, serviceId: deviceId === "synthetic" ? 1 : 2, name: deviceId };
    return route.fulfill({ contentType: "application/proto", body: guideResponse({ channels: [channel], programs: [{ ...channel, id: String(startTime), eventId: 1, title: deviceId, startTime, durationSeconds: 3600 }] }) });
  });
  await page.goto("/#guide");
  await expect(page.locator("#status")).toHaveText("All reads completed.");
  const date = page.getByLabel("Date · JST", { exact: true });
  const tomorrow = new Date(`${await date.inputValue()}T12:00:00Z`);
  tomorrow.setUTCDate(tomorrow.getUTCDate() + 1);
  await date.fill(tomorrow.toISOString().slice(0, 10));
  await expect(page.locator("#status")).toHaveText("All reads completed.");
  await expect(page.locator(".timeline-channel")).toHaveCount(2);
  await page.getByRole("button", { name: "Program: secondary", exact: true }).first().click();
  await expect(page.getByRole("combobox", { name: "Recording device", exact: true }).locator("option")).toHaveText(["secondary"]);
});

test("searches every device, merges shared airings, and names a device that failed", async ({ page }) => {
  await page.goto("/#guide");
  await page.getByLabel("Search all upcoming programs").fill("guide 23");
  await page.getByLabel("Broadcasts to search").selectOption("2");
  await page.getByRole("button", { name: "Search", exact: true }).click();
  await expect(page.locator("#program-notice").getByRole("alert")).toContainText("offline: Read failed");
  await expect(page.locator("#program-summary")).toHaveText("Search incomplete. Some matches may be missing.");
  await expect(page.locator("#program-matches article")).toHaveCount(16);
  await page.locator("#program-matches article").last().getByRole("button").click();
  await expect(page.getByRole("combobox", { name: "Recording device", exact: true }).locator("option")).toHaveText(["synthetic", "secondary"]);
});
