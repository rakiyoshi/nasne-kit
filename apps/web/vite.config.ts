import { defineConfig } from "vite";

export default defineConfig({
  server: {
    proxy: {
      "/nasne.v1.ConnectivityService/": "http://127.0.0.1:8080",
    },
  },
});
