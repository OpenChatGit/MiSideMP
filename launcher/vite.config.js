import { defineConfig } from "vite";
export default defineConfig({
  clearScreen: false,
  server: { host: "127.0.0.1", port: 1420, strictPort: true,
    proxy: { "/news-api": { target: "http://127.0.0.1:8080", rewrite: path => path.replace(/^\/news-api/, "") } } },
});
