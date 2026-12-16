import { expect, test } from "@playwright/test";

test("browser Connect round trip and RPC validation", async ({ page }) => {
  await page.goto("/");
  const input = page.getByLabel("Text (up to 1024 UTF-8 bytes)");
  const button = page.getByRole("button", { name: "Send" });
  const status = page.getByRole("status");

  for (const text of ["Hello, 世界 🦀", "", "a".repeat(1024)]) {
    await input.fill(text);
    const response = page.waitForResponse((response) =>
      response.url().endsWith("/nasne.v1.ConnectivityService/Echo"),
    );
    await button.click();
    const rpc = await response;
    expect(rpc.request().headers()["content-type"]).toBe("application/proto");
    expect(rpc.status()).toBe(200);
    await expect(status).toHaveText(`Echo: ${text}`);
    await expect(button).toBeEnabled();
  }

  await input.fill("é".repeat(513));
  await button.click();
  await expect(status).toContainText("[invalid_argument]");
  await expect(button).toBeEnabled();
});

test("browser reports a transport failure", async ({ page }) => {
  await page.goto("/");
  await page.route("**/nasne.v1.ConnectivityService/Echo", (route) => route.abort());
  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.getByRole("status")).toContainText("Failed to fetch");
  await expect(page.getByRole("button", { name: "Send" })).toBeEnabled();
});
