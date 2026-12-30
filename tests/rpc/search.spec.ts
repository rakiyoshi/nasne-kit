import { expect, test, type Page } from "@playwright/test";
import { searchRequest, searchResponse } from "../../packages/api-client/tests/guide-fixture";
import { apiPort, devPort, previewPort, bunPort } from "./ports";

const rpc = "**/nasne.v1.ProgramService/SearchPrograms";
const matches = (page: Page) => page.locator("#program-matches article");

async function search(page: Page, query: string, band = "") {
  await page.getByLabel("Search all upcoming programs").fill(query);
  await page.getByLabel("Broadcasts to search").selectOption(band);
  await page.getByRole("button", { name: "Search", exact: true }).click();
}

// The mock guide covers eight days from the real JST day, so pin 13:30 JST on that day.
test.beforeEach(async ({ page }) => {
  const today = new Date(Date.now() + 9 * 3600_000).toISOString().slice(0, 10);
  await page.clock.setFixedTime(new Date(today + "T04:30:00Z"));
});

for (const port of [devPort, previewPort, bunPort]) {
  test.describe(`Program search on port ${port}`, () => {
    test.use({ baseURL: `http://127.0.0.1:${port}` });

    test("finds upcoming programs on other days and bands with half-width Japanese text", async ({ page }) => {
      await page.goto("/#guide");
      await expect(page.getByRole("status")).toHaveText("All reads completed.");
      await expect(page.locator("#program-results")).toBeHidden();
      // One program a day for eight days in three bands.
      await search(page, "ﾆｭｰｽ");
      await expect(page.locator("#program-summary")).toHaveText("24 programs found.");
      await expect(matches(page)).toHaveCount(24);
      await expect(page.locator("#program-more")).toBeHidden();
      await expect(matches(page).first()).toContainText("21:00 JST");
      await matches(page).last().getByRole("button").click();
      await expect(page.getByRole("dialog")).toContainText("ニュース");
      await expect(page.getByRole("dialog")).toContainText("104:14:102:");
      await page.keyboard.press("Escape");
      // The loaded day is unchanged.
      await expect(page.locator(".timeline-program")).toHaveCount(48);

      await search(page, "ＧＵＩＤＥ １３", "3");
      // Today's 13:00 program is still on air at 13:30.
      await expect(page.locator("#program-summary")).toHaveText("16 programs found.");
      await search(page, "guide 12", "3");
      await expect(page.locator("#program-summary")).toHaveText("14 programs found.");
      await search(page, "missing-program");
      await expect(page.locator("#program-matches")).toHaveText("No upcoming programs match.");
      for (const width of [1440, 375, 320]) {
        await page.setViewportSize({ width, height: 900 });
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      }
      await page.getByRole("button", { name: "Clear search" }).click();
      await expect(page.locator("#program-results")).toBeHidden();
    });

    test("adds pages in order without repeating programs", async ({ page }) => {
      const requests: { offset: number; startTime?: bigint }[] = [];
      page.on("request", request => {
        if (request.url().endsWith("/SearchPrograms")) requests.push(searchRequest(request.postDataBuffer()!));
      });
      await page.goto("/#guide");
      await search(page, "guide 23");
      await expect(page.locator("#program-summary")).toHaveText("32 programs shown. More are available.");
      await page.getByRole("button", { name: "Show more" }).click();
      await expect(page.locator("#program-summary")).toHaveText("48 programs found.");
      await expect(matches(page)).toHaveCount(48);
      await expect(page.locator("#program-more")).toBeHidden();
      expect(requests.map(request => request.offset)).toEqual([0, 32]);
      expect(requests[1]!.startTime).toBe(requests[0]!.startTime);
    });
  });
}

test("keeps a partly failed search marked as incomplete on later pages", async ({ page }) => {
  await page.route(rpc, route => {
    const { offset } = searchRequest(route.request().postDataBuffer()!);
    return route.fulfill({ contentType: "application/proto", body: searchResponse(offset
      ? { programs: [{ id: "2", title: "<img src=x> second" }], totalCount: 2 }
      : { programs: [{ id: "1", title: "First" }], totalCount: 2, nextOffset: 1, unavailableBroadcastingTypes: [2, 4] }) });
  });
  await page.goto("/#guide");
  await search(page, "anything");
  const results = page.locator("#program-results");
  await expect(results.getByRole("alert")).toHaveText("synthetic: Terrestrial, CS could not be searched. Search again to retry.");
  await expect(page.locator("#program-summary")).toHaveText("Search incomplete. Some matches may be missing.");
  await page.getByRole("button", { name: "Show more" }).click();
  await expect(matches(page)).toHaveCount(2);
  await expect(page.locator("#program-summary")).toHaveText("Search incomplete. Some matches may be missing.");
  await expect(results.getByRole("alert")).toHaveCount(1);
  await expect(results.locator("img")).toHaveCount(0);
});

test("reports a failed search without claiming that nothing matched, then recovers", async ({ page }) => {
  await page.route(rpc, route => route.fulfill({ status: 503, contentType: "application/json", body: '{"code":"unavailable","message":"private-detail"}' }));
  await page.goto("/#guide");
  await search(page, "guide 12", "2");
  const results = page.locator("#program-results");
  await expect(results.getByRole("alert")).toContainText("synthetic: Read failed (Unavailable)");
  await expect(results).not.toContainText("private-detail");
  await expect(results).not.toContainText("No upcoming programs match.");
  await expect(page.locator("#program-summary")).toHaveText("Search incomplete. Some matches may be missing.");
  await page.unrouteAll();
  await search(page, "guide 12", "2");
  await expect(page.locator("#program-summary")).toHaveText("14 programs found.");
  await expect(results.getByRole("alert")).toHaveCount(0);
});

test("rejects unauthenticated and invalid searches at the API", async ({ request }) => {
  const call = (data: object, token?: string) => request.post(`http://127.0.0.1:${apiPort}/nasne.v1.ProgramService/SearchPrograms`, {
    data: { deviceId: "synthetic", ...data },
    headers: { "connect-protocol-version": "1", ...(token ? { authorization: `Bearer ${token}` } : {}) },
  });
  expect((await (await call({ query: "guide" })).json()).code).toBe("unauthenticated");
  expect((await (await call({ query: "" }, "synthetic-test-token-00000000000000")).json()).code).toBe("invalid_argument");
});
