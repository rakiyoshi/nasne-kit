import process from "node:process";
import { defineConfig, type Connect, type Plugin } from "vite";
import { readMethods, writeMethods, rpcStatus, webConfig } from "./web-config";

export default defineConfig(({ command, isPreview }) => {
  // Build artifacts never contain connection settings or credentials.
  if (command === "build" && !isPreview) return { envDir: false };

  const { origin, token, writeToken } = webConfig(process.env);

  const guard: Connect.NextHandleFunction = (request, response, next) => {
    if (!request.url?.startsWith("/nasne.v1.")) return next();
    const headers = new Headers();
    for (const name of ["host", "origin", "sec-fetch-site"]) {
      const value = request.headers[name];
      if (value !== undefined) headers.set(name, Array.isArray(value) ? value.join(",") : value);
    }
    const denied = rpcStatus(request.method ?? "", request.url, headers, `http://127.0.0.1:${request.socket.localPort}`);
    if (denied) { response.writeHead(denied).end(); return; }
    if (writeMethods.has(request.url) && writeToken === undefined) { response.writeHead(403).end(); return; }
    if (writeMethods.has(request.url) && request.headers.authorization === undefined) request.headers.authorization = `Bearer ${writeToken}`;
    const isRead = readMethods.has(request.url);
    if (isRead && request.headers.authorization === undefined) {
      request.headers.authorization = `Bearer ${token}`;
    }
    response.setHeader("Cache-Control", "no-store");
    next();
  };
  const access: Plugin = {
    name: "local-rpc-access",
    configureServer(server) { server.middlewares.use(guard); },
    configurePreviewServer(server) { server.middlewares.use(guard); },
  };
  return {
    envDir: false,
    plugins: [access],
    server: {
      host: "127.0.0.1",
      port: 5173,
      strictPort: true,
      cors: false,
      proxy: {
        "/nasne.v1.": { target: origin, proxyTimeout: 32_000, followRedirects: false },
      },
    },
    preview: { host: "127.0.0.1", port: 5173, strictPort: true, cors: false },
  };
});
