import { isIP } from "node:net";
import { fileURLToPath } from "node:url";
import { httpOrigin, readMethods, writeMethods, rpcStatus, webConfig } from "./web-config.ts";

export async function startWebServer(env = process.env, directory = new URL("./dist/", import.meta.url)) {
  const { origin, token, writeToken } = webConfig(env);
  const hostname = env.NASNE_WEB_HOST ?? "127.0.0.1";
  if (!isIP(hostname)) throw new Error("NASNE_WEB_HOST must be an IP address");
  const port = env.NASNE_WEB_PORT ?? "5173";
  if (!/^\d{1,5}$/.test(port) || Number(port) > 65535) throw new Error("NASNE_WEB_PORT must be an integer from 0 to 65535");
  const publicOrigin = env.NASNE_WEB_ORIGIN === undefined ? undefined : httpOrigin(env.NASNE_WEB_ORIGIN, "NASNE_WEB_ORIGIN");
  const root = fileURLToPath(directory);
  const files = new Map();
  for (const name of new Bun.Glob("**/*").scanSync({ cwd: root, onlyFiles: true, followSymlinks: false })) {
    files.set(`/${name}`, Bun.file(`${root}/${name}`));
  }
  if (!files.has("/index.html")) throw new Error("Web assets are missing; run the Web build first");

  const server = Bun.serve({
    hostname, port: Number(port), development: false, maxRequestBodySize: 16 * 1024, idleTimeout: 35,
    async fetch(request) {
      const url = new URL(request.url);
      if (url.pathname.startsWith("/nasne.v1.")) {
        const path = url.pathname + url.search;
        const denied = rpcStatus(request.method, path, request.headers, publicOrigin ?? `http://127.0.0.1:${server.port}`);
        if (denied) return new Response(null, { status: denied });
        if (writeMethods.has(path) && writeToken === undefined) return new Response(null, { status: 403 });
        const headers = new Headers();
        for (const name of ["content-type", "connect-protocol-version", "connect-timeout-ms", "authorization"]) {
          if (request.headers.has(name)) headers.set(name, request.headers.get(name));
        }
        if (writeMethods.has(path) && !headers.has("authorization")) headers.set("authorization", `Bearer ${writeToken}`);
        if (readMethods.has(path) && !headers.has("authorization")) headers.set("authorization", `Bearer ${token}`);
        try {
          const response = await fetch(origin + path, {
            method: "POST", headers, body: await request.arrayBuffer(), redirect: "error",
            signal: AbortSignal.any([request.signal, AbortSignal.timeout(writeMethods.has(path) ? 32_000 : 12_000)]),
          });
          return new Response(response.body, {
            status: response.status,
            headers: { "Content-Type": response.headers.get("content-type") ?? "application/octet-stream", "Cache-Control": "no-store" },
          });
        } catch {
          return Response.json({ code: "unavailable", message: "API request failed." }, { status: 502, headers: { "Cache-Control": "no-store" } });
        }
      }
      if (request.method !== "GET" && request.method !== "HEAD") return new Response(null, { status: 405 });
      if (publicOrigin === undefined && request.headers.get("host") === `localhost:${server.port}`) {
        return new Response(null, { status: 302, headers: {
          Location: `http://127.0.0.1:${server.port}${url.pathname}${url.search}`, "Cache-Control": "no-store",
        } });
      }
      const file = files.get(url.pathname === "/" ? "/index.html" : url.pathname);
      if (!file) return new Response(null, { status: 404 });
      return new Response(request.method === "HEAD" ? null : file, {
        headers: { "Content-Type": file.type, "Cache-Control": "no-cache", "X-Content-Type-Options": "nosniff" },
      });
    },
    error() { return new Response("Web request failed.", { status: 500 }); },
  });
  return server;
}

if (import.meta.main) {
  const server = await startWebServer();
  console.error(`nasne-web listening on port ${server.port}`);
  for (const signal of ["SIGINT", "SIGTERM"]) process.once(signal, () => { server.stop(true); });
}
