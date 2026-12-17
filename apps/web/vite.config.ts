import process from "node:process";
import { defineConfig, type Connect, type Plugin } from "vite";

const readMethods = new Set([
  "/nasne.v1.DeviceService/ListDevices",
  "/nasne.v1.DeviceService/GetDeviceStatus",
  "/nasne.v1.StorageService/ListStorage",
  "/nasne.v1.StorageService/GetStorageInfo",
]);

export default defineConfig(({ command, isPreview }) => {
  // Build artifacts never contain connection settings or credentials.
  if (command === "build" && !isPreview) return { envDir: false };

  let origin: URL;
  try {
    origin = new URL(process.env.NASNE_API_ORIGIN ?? "");
    if (!["http:", "https:"].includes(origin.protocol) || origin.username || origin.password ||
        origin.pathname !== "/" || origin.search || origin.hash) throw new Error();
  } catch {
    throw new Error("NASNE_API_ORIGIN must be an HTTP(S) origin without credentials, path, query, or fragment");
  }
  const token = process.env.NASNE_API_TOKEN ?? "";
  if (!/^[A-Za-z0-9._~+/=-]{32,128}$/.test(token)) {
    throw new Error("NASNE_API_TOKEN must contain 32-128 bearer-token characters");
  }

  const guard: Connect.NextHandleFunction = (request, response, next) => {
    if (!request.url?.startsWith("/nasne.v1.")) return next();
    const host = `127.0.0.1:${request.socket.localPort}`;
    const site = request.headers["sec-fetch-site"];
    if (request.headers.host !== host ||
        (request.headers.origin !== undefined && request.headers.origin !== `http://${host}`) ||
        (site !== undefined && site !== "same-origin" && site !== "none")) {
      response.writeHead(403).end();
      return;
    }
    const isRead = readMethods.has(request.url);
    if (request.method !== "POST" || (!isRead && request.url !== "/nasne.v1.ConnectivityService/Echo")) {
      response.writeHead(404).end();
      return;
    }
    if (isRead && request.headers.authorization === undefined) {
      request.headers.authorization = `Bearer ${token}`;
    }
    response.setHeader("Cache-Control", "no-store");
    next();
  };
  const access: Plugin = {
    name: "local-read-access",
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
        "/nasne.v1.": { target: origin.origin, proxyTimeout: 12_000, followRedirects: false },
      },
    },
    preview: { host: "127.0.0.1", port: 5173, strictPort: true, cors: false },
  };
});
