// Production build of the demo (e2e/demo.html) for speed measurements: the React dev build is several times slower,
// so measure the same build the app ships. Output dir comes from DEMO_OUT; open <dir>/e2e/demo.html via any
// static server. Run: DEMO_OUT=/tmp/demo node_modules/.bin/vite build -c e2e/vite.demo.config.mjs
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  root: new URL("..", import.meta.url).pathname,
  base: "./",
  logLevel: "warn",
  build: {
    target: "es2022",
    outDir: process.env.DEMO_OUT ?? "dist-demo",
    emptyOutDir: true,
    rollupOptions: { input: "e2e/demo.html" },
  },
});
