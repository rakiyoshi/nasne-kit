import { expect, test } from "@playwright/test";

const moduleUrl = `/@fs${new URL("../../packages/api-client/src/index.ts", import.meta.url).pathname}`;
const token = "synthetic-test-token-00000000000000";

test("browser client reads Device/Storage over authenticated binary Connect", async ({ page }) => {
  await page.goto("/#devices");
  await expect(page.getByRole("status")).toHaveText("All reads completed.");
  const rpcResponse = page.waitForResponse((response) => response.url().endsWith("/nasne.v1.DeviceService/ListDevices"));
  const result = await page.evaluate(async ({ moduleUrl, token }) => {
    const { createNasneClient } = await import(moduleUrl);
    const client = createNasneClient(location.origin, token);
    const devices = await client.device.listDevices({});
    const status = await client.device.getDeviceStatus({ deviceId: "synthetic" });
    const disks = await client.storage.listStorage({ deviceId: "synthetic" });
    const info = await client.storage.getStorageInfo({ deviceId: "synthetic", storageId: 7 });
    const missing = await client.storage.getStorageInfo({ deviceId: "synthetic", storageId: 0 });
    return {
      id: devices.devices[0].id,
      name: status.name,
      tuning: status.tuningStatus.status.toString(),
      ids: disks.storage.map((disk: { id: number }) => disk.id),
      total: info.storage.totalBytes.toString(),
      totalType: typeof info.storage.totalBytes,
      missingTotal: missing.storage.totalBytes === undefined,
      used: missing.storage.usedBytes.toString(),
    };
  }, { moduleUrl, token });
  const rpc = await rpcResponse;
  expect(rpc.status()).toBe(200);
  expect(rpc.request().headers()["content-type"]).toBe("application/proto");
  expect(rpc.request().headers()["authorization"]).toBe(`Bearer ${token}`);
  expect(result).toEqual({
    id: "synthetic", name: "Synthetic nasne", tuning: "987", ids: [0, 7],
    total: "18446744073709551615", totalType: "bigint", missingTotal: true, used: "0",
  });
});

test("browser client exposes authentication and validation errors", async ({ page }) => {
  await page.goto("/#devices");
  await expect(page.getByRole("status")).toHaveText("All reads completed.");
  const errors = await page.evaluate(async ({ moduleUrl, token }) => {
    const { createNasneClient } = await import(moduleUrl);
    const valid = createNasneClient(location.origin, token);
    const invalid = createNasneClient(location.origin, "wrong-token");
    const errors = [];
    for (const call of [
      () => invalid.device.listDevices({}),
      () => valid.device.getDeviceStatus({ deviceId: "http://127.0.0.1" }),
      () => valid.storage.getStorageInfo({ deviceId: "synthetic" }),
    ]) {
      try { await call(); errors.push("unexpected success"); }
      catch (error) { errors.push(String(error)); }
    }
    return errors;
  }, { moduleUrl, token });
  expect(errors[0]).toContain("[unauthenticated]");
  expect(errors[1]).toContain("[invalid_argument]");
  expect(errors[2]).toContain("[invalid_argument]");
});
