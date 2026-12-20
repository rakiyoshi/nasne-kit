import { afterEach, beforeEach, expect, test } from "bun:test";
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { startWebServer } from "../apps/web/server.mjs";
import { createNasneClient } from "../packages/api-client/src/index.ts";

const token = "synthetic-test-token-00000000000000";
const path = "/nasne.v1.DeviceService/ListDevices";
let directory, env, web, upstream, reply, requests;

beforeEach(async () => {
  directory = await mkdtemp(join(tmpdir(), "nasne-web-"));
  await mkdir(join(directory, "dist/assets"), { recursive: true });
  await writeFile(join(directory, "dist/index.html"), "<!doctype html><title>Synthetic Web</title>");
  await writeFile(join(directory, "dist/assets/app.js"), "console.log('synthetic');");
  await writeFile(join(directory, "private.txt"), "private-fixture");
  requests = [];
  reply = () => Response.json({ devices: [{ id: "synthetic" }] });
  upstream = Bun.serve({ hostname: "127.0.0.1", port: 0, idleTimeout: 35, async fetch(request) {
    requests.push({ url: request.url, headers: request.headers, body: await request.text() });
    return reply();
  } });
  env = { NASNE_API_ORIGIN: upstream.url.origin, NASNE_API_TOKEN: token, NASNE_WEB_PORT: "0" };
  web = await startWebServer(env, pathToFileURL(join(directory, "dist/")));
});

afterEach(async () => {
  await web?.stop(true);
  await upstream?.stop(true);
  await rm(directory, { recursive: true, force: true });
});

function call(suffix = path, options = {}) {
  return fetch(new URL(suffix, web.url), { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}", ...options });
}

test("serves only build files, including HEAD, without connection settings", async () => {
  const index = await fetch(web.url);
  expect(index.status).toBe(200);
  expect(index.headers.get("content-type")).toContain("text/html");
  expect(await index.text()).not.toContain(token);
  const asset = await fetch(new URL("assets/app.js", web.url));
  expect(asset.status).toBe(200);
  expect(asset.headers.get("content-type")).toContain("javascript");
  const head = await fetch(web.url, { method: "HEAD" });
  expect(head.status).toBe(200);
  expect(await head.text()).toBe("");
  for (const suffix of ["/.env", "/server.mjs", "/private.txt", "/assets/%2e%2e/%2e%2e/private.txt", "/missing.js"]) {
    expect((await fetch(new URL(suffix, web.url))).status).toBe(404);
  }
  expect((await call("/")).status).toBe(405);
  expect(requests).toHaveLength(0);
});

test("forwards Connect bytes and server-held authentication without leaking headers", async () => {
  reply = () => new Response(new Uint8Array([0, 255, 17]), { headers: { "Content-Type": "application/proto", "Set-Cookie": "private=1", "Access-Control-Allow-Origin": "*" } });
  const response = await call(path, { headers: { "Content-Type": "application/proto", "Connect-Protocol-Version": "1", Cookie: "browser=private" }, body: new Uint8Array([0, 128]) });
  expect(response.status).toBe(200);
  expect(new Uint8Array(await response.arrayBuffer())).toEqual(new Uint8Array([0, 255, 17]));
  expect(response.headers.get("cache-control")).toBe("no-store");
  expect(response.headers.has("set-cookie")).toBe(false);
  expect(response.headers.has("access-control-allow-origin")).toBe(false);
  expect(requests[0].headers.get("authorization")).toBe(`Bearer ${token}`);
  expect(requests[0].headers.get("connect-protocol-version")).toBe("1");
  expect(requests[0].headers.has("cookie")).toBe(false);
  await call(path, { headers: { Authorization: "Bearer explicit-client-token" } });
  expect(requests[1].headers.get("authorization")).toBe("Bearer explicit-client-token");
});

test("redirects localhost pages to the default RPC origin without relaxing RPC checks", async () => {
  const alias = new URL(web.url);
  alias.hostname = "localhost";
  for (const method of ["GET", "HEAD"]) {
    const response = await fetch(new URL("/?preview=1", alias), { method, redirect: "manual" });
    expect(response.status).toBe(302);
    expect(response.headers.get("location")).toBe(new URL("/?preview=1", web.url).href);
    expect(response.headers.get("cache-control")).toBe("no-store");
  }
  const page = await fetch(alias);
  expect(page.status).toBe(200);
  expect(page.url).toBe(web.url.href);
  const rpc = await fetch(new URL(path, new URL(page.url).origin), {
    method: "POST", headers: { Origin: new URL(page.url).origin, "Content-Type": "application/json" }, body: "{}",
  });
  expect(rpc.status).toBe(200);
  expect((await call(path, { headers: { Host: alias.host, Origin: alias.origin } })).status).toBe(403);
  expect(requests).toHaveLength(1);
});

test("does not redirect localhost when a public origin is explicitly configured", async () => {
  await web.stop(true);
  web = await startWebServer({ ...env, NASNE_WEB_ORIGIN: "https://web.example.invalid" }, pathToFileURL(join(directory, "dist/")));
  const page = await fetch(web.url, { headers: { Host: `localhost:${web.port}` }, redirect: "manual" });
  expect(page.status).toBe(200);
  expect(page.headers.has("location")).toBe(false);
  expect((await call(path, { headers: { Host: `localhost:${web.port}` } })).status).toBe(403);
  expect(requests).toHaveLength(0);
});

test("rejects cross-origin, altered Host, non-POST and unknown methods before forwarding", async () => {
  for (const headers of [{ Origin: "https://untrusted.example" }, { Host: "untrusted.example" }, { "Sec-Fetch-Site": "cross-site" }]) {
    expect((await call(path, { headers })).status).toBe(403);
  }
  expect((await fetch(new URL(path, web.url))).status).toBe(404);
  for (const suffix of ["/nasne.v1.DeviceService/Write", path + "?query=1", "/nasne.v1.DeviceService/ListDevices/"]) {
    expect((await call(suffix)).status).toBe(404);
  }
  expect(requests).toHaveLength(0);
  expect((await call(path, { headers: { Origin: web.url.origin, "Sec-Fetch-Site": "same-origin" } })).status).toBe(200);
});

test("does not follow upstream redirects or expose connection failures, and recovers", async () => {
  reply = () => Response.redirect(upstream.url.origin + "/private-redirect");
  const redirect = await call();
  expect(redirect.status).toBe(502);
  expect(await redirect.text()).not.toContain(upstream.url.origin);
  expect(requests).toHaveLength(1);
  await upstream.stop(true);
  const unavailable = await call();
  expect(unavailable.status).toBe(502);
  expect(await unavailable.json()).toEqual({ code: "unavailable", message: "API request failed." });
  upstream = Bun.serve({ hostname: "127.0.0.1", port: Number(new URL(env.NASNE_API_ORIGIN).port), fetch: () => Response.json({ devices: [] }) });
  expect((await call()).status).toBe(200);
});

test("rejects oversized request bodies without contacting the API", async () => {
  const response = await call(path, { body: "x".repeat(16 * 1024 + 1) });
  expect(response.status).toBe(413);
  expect(requests).toHaveLength(0);
});

test("configuration errors do not disclose values and missing assets fail startup", async () => {
  const root = pathToFileURL(join(directory, "dist/"));
  for (const [name, value] of [
    ["NASNE_API_ORIGIN", "http://user:private@localhost"], ["NASNE_API_TOKEN", "private-invalid"],
    ["NASNE_WEB_HOST", "private.invalid"], ["NASNE_WEB_PORT", "65536"], ["NASNE_WEB_PORT", "-1"],
    ["NASNE_WEB_PORT", "5173junk"], ["NASNE_WEB_PORT", ""], ["NASNE_WEB_ORIGIN", "http://localhost/private"],
  ]) {
    await expect(startWebServer({ ...env, [name]: value }, root)).rejects.toThrow(new RegExp(`^${name} must`));
  }
  await rm(join(directory, "dist/index.html"));
  await expect(startWebServer(env, root)).rejects.toThrow("Web assets are missing");
});

test("allows guide reads beyond the former browser and proxy deadlines", async () => {
  reply = async () => {
    await Bun.sleep(13_000);
    return new Response(new Uint8Array(), { headers: { "Content-Type": "application/proto" } });
  };
  const client = createNasneClient(web.url.origin);
  const result = await client.program.getProgramGuide({ deviceId: "synthetic", broadcastingType: 2, startTime: 1n, endTime: 2n });
  expect(result.programs).toEqual([]);
  expect(requests).toHaveLength(1);
  const remaining = Number(requests[0].headers.get("connect-timeout-ms"));
  expect(remaining).toBeGreaterThan(25_000);
  expect(remaining).toBeLessThanOrEqual(30_000);
}, 20_000);

test("bounds upstream request time and returns a sanitized error", async () => {
  reply = () => new Promise(() => {});
  const response = await call();
  expect(response.status).toBe(502);
  expect(await response.json()).toEqual({ code: "unavailable", message: "API request failed." });
}, 35_000);

test("write forwarding is opt-in, requires Origin, and uses a separate credential", async () => {
  const writePath = "/nasne.v1.ReservationService/CreateReservation";
  expect((await call(writePath, { headers: { Origin: web.url.origin } })).status).toBe(403);
  expect(requests).toHaveLength(0);
  await web.stop(true);
  const writeToken = "synthetic-write-token-0000000000000000";
  web = await startWebServer({ ...env, NASNE_API_WRITE_TOKEN: writeToken }, pathToFileURL(join(directory, "dist/")));
  expect((await call(writePath)).status).toBe(403);
  expect((await call(writePath, { headers: { Origin: "https://untrusted.invalid" } })).status).toBe(403);
  expect(requests).toHaveLength(0);
  await call(writePath, { headers: { Origin: web.url.origin } });
  expect(requests[0].headers.get("authorization")).toBe(`Bearer ${writeToken}`);
  await call(writePath, { headers: { Origin: web.url.origin, Authorization: "Bearer explicit-writer" } });
  expect(requests[1].headers.get("authorization")).toBe("Bearer explicit-writer");
  await call();
  expect(requests[2].headers.get("authorization")).toBe(`Bearer ${token}`);
  await expect(startWebServer({ ...env, NASNE_API_WRITE_TOKEN: token }, pathToFileURL(join(directory, "dist/")))).rejects.toThrow("distinct");
});
