import { expect, test } from "@playwright/test";

test.describe("Japanese and English interface", () => {
  test.use({ locale: "ja-JP" });

  test("localizes all views and retains an explicit selection after reload", async ({ page }) => {
    await page.goto("/#devices");
    await expect(page.locator("html")).toHaveAttribute("lang", "ja");
    await expect(page.getByRole("status")).toHaveText("すべての読み込みが完了しました。");
    await expect(page).toHaveTitle("nasne-kit · デバイス");
    await expect(page.locator("#device")).toContainText("ネットワーク ID");
    await expect(page.locator("#storage")).toContainText("使用済み");
    await page.getByRole("link", { name: "録画番組", exact: true }).click();
    await expect(page.getByRole("status")).toHaveText("すべての読み込みが完了しました。");
    await expect(page.getByPlaceholder("読み込み済みの録画番組を検索…")).toBeVisible();
    await page.locator("#recordings button").first().click();
    await expect(page.locator("#detail-label")).toHaveText("録画番組");
    await expect(page.locator("#detail-fields")).toContainText("長さ");
    await page.getByRole("button", { name: "閉じる" }).click();
    await page.getByRole("link", { name: "番組表", exact: true }).click();
    await expect(page.getByRole("status")).toHaveText("すべての読み込みが完了しました。");
    await expect(page.getByRole("combobox", { name: "放送種別", exact: true })).toBeVisible();
    await page.getByRole("link", { name: "録画予約", exact: true }).click();
    await expect(page.getByRole("status")).toHaveText("すべての読み込みが完了しました。");
    await expect(page.locator("#reservation-note")).toContainText("警告にはデバイス");
    await page.getByRole("combobox", { name: "言語" }).selectOption("en");
    await expect(page.getByRole("status")).toHaveText("All reads completed.");
    await expect(page.locator("html")).toHaveAttribute("lang", "en");
    await expect(page).toHaveTitle("nasne-kit · Reservations");
    await page.reload();
    await expect(page.getByRole("combobox", { name: "Language" })).toHaveValue("en");
    await expect(page.getByRole("status")).toHaveText("All reads completed.");
    await page.getByRole("combobox", { name: "Language" }).selectOption("ja");
    await page.getByRole("link", { name: "概要", exact: true }).click();
    await expect(page.getByRole("status")).toHaveText("すべての読み込みが完了しました。");
    await expect(page.locator("#overview-title")).toHaveText("概要");
    await page.setViewportSize({ width: 375, height: 812 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  });

  test("handles disabled storage and renders safe localized errors", async ({ page }) => {
    await page.addInitScript(() => {
      Storage.prototype.getItem = () => { throw new Error("Storage disabled"); };
      Storage.prototype.setItem = () => { throw new Error("Storage disabled"); };
    });
    await page.route("**/nasne.v1.DeviceService/ListDevices", route => route.fulfill({
      status: 401, contentType: "application/json",
      body: JSON.stringify({ code: "unauthenticated", message: "private-upstream-detail" }),
    }));
    await page.goto("/#devices");
    await expect(page.getByRole("alert")).toContainText("認証に失敗しました");
    await expect(page.locator("body")).not.toContainText("private-upstream-detail");
    await page.getByRole("combobox", { name: "言語" }).selectOption("en");
    await expect(page.getByRole("alert")).toContainText("Authentication failed");
    await expect(page.locator("html")).toHaveAttribute("lang", "en");
  });
});
