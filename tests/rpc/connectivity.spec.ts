import { expect, test } from "@playwright/test";

const moduleUrl = `/@fs${new URL("../../packages/api-client/src/index.ts", import.meta.url).pathname}`;

test("browser Connect round trip and RPC validation", async ({ page }) => {
  await page.goto("/#devices");
  for (const text of ["Hello, 世界 🦀", "", "a".repeat(1024)]) {
    const response = page.waitForResponse((response) =>
      response.url().endsWith("/nasne.v1.ConnectivityService/Echo"),
    );
    const echoed = await page.evaluate(async ({ moduleUrl, text }) => {
      const { createConnectivityClient } = await import(moduleUrl);
      return (await createConnectivityClient(location.origin).echo({ text })).text;
    }, { moduleUrl, text });
    const rpc = await response;
    expect(rpc.request().headers()["content-type"]).toBe("application/proto");
    expect(rpc.status()).toBe(200);
    expect(echoed).toBe(text);
  }

  const error = await page.evaluate(async (moduleUrl) => {
    const { createConnectivityClient } = await import(moduleUrl);
    try { await createConnectivityClient(location.origin).echo({ text: "é".repeat(513) }); }
    catch (error) { return String(error); }
  }, moduleUrl);
  expect(error).toContain("[invalid_argument]");
});

test("browser reports a transport failure", async ({ page }) => {
  await page.goto("/#devices");
  await page.route("**/nasne.v1.ConnectivityService/Echo", (route) => route.abort());
  const error = await page.evaluate(async (moduleUrl) => {
    const { createConnectivityClient } = await import(moduleUrl);
    try { await createConnectivityClient(location.origin).echo({ text: "hello" }); }
    catch (error) { return String(error); }
  }, moduleUrl);
  expect(error).toContain("Failed to fetch");
});
