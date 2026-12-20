import { expect, test } from "@playwright/test";

const screens = {
  overview: "#recent-recordings article",
  library: "#recordings article",
  guide: ".timeline-program",
  reservations: "#reservation-list article",
  devices: "#device > *",
};

for (const [view, selector] of Object.entries(screens)) {
  test(view, async ({ page }, info) => {
    // Match the synthetic guide's rolling JST date and populated afternoon window.
    const today = new Date(Date.now() + 9 * 3600_000).toISOString().slice(0, 10);
    await page.clock.setFixedTime(new Date(today + "T04:30:00Z"));
    await page.goto("/#" + view);
    await expect(page.getByRole("status")).toHaveText("All reads completed.");
    await expect(page.locator(selector).first()).toBeVisible();
    const screenshot = await page.screenshot({
      path: info.outputPath(`${info.project.name}-${view}.png`),
      animations: "disabled",
      fullPage: true,
    });
    await info.attach(`${info.project.name}-${view}`, { body: screenshot, contentType: "image/png" });
  });
}
