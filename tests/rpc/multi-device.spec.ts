import { expect, test } from "@playwright/test";

test("lists every configured device and reads only the selected one", async ({ page }) => {
  const device = page.getByRole("region", { name: "Device", exact: true });
  const select = page.getByRole("combobox", { name: "Device" });
  await page.goto("/#devices");
  await expect(page.getByRole("status")).toHaveText("All reads completed.");
  await expect(select).toBeVisible();
  await expect(select.locator("option")).toHaveText(["synthetic", "offline"]);
  await expect(select).toHaveValue("synthetic");
  await expect(device).toContainText("Synthetic nasne");

  await select.selectOption("offline");
  await expect(page.getByRole("status")).toHaveText("Some reads failed. Refresh to try again.");
  await expect(device).not.toContainText("Synthetic nasne");
  await expect(page.locator("#connected-device")).toHaveText("offline");

  // The selection survives a reload, and the other device keeps working.
  await page.reload();
  await expect(select).toHaveValue("offline");
  await expect(page.getByRole("status")).toHaveText("Some reads failed. Refresh to try again.");
  await page.goto("/#library");
  await expect(page.getByRole("status")).toHaveText("Some reads failed. Refresh to try again.");
  await select.selectOption("synthetic");
  await expect(page.getByRole("status")).toHaveText("All reads completed.");
  await expect(page.locator("#recordings article").first()).toBeVisible();
  await page.goto("/#devices");
  await expect(page.getByRole("status")).toHaveText("All reads completed.");
  await expect(page.locator("#connected-device")).toHaveText("Synthetic nasne");
});

test("falls back to the first device when the saved selection is no longer configured", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("nasne-kit.device", "removed"));
  await page.goto("/#devices");
  await expect(page.getByRole("status")).toHaveText("All reads completed.");
  await expect(page.getByRole("combobox", { name: "Device" })).toHaveValue("synthetic");
});
