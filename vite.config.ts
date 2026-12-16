import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

// The dev server port comes from the environment; Tauri picks it up from tauri.conf.json (devUrl).
const port = Number(process.env.WORKFLOWICE_DEV_PORT ?? 1420);

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port, strictPort: true, host: "127.0.0.1" },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: { target: "es2022", outDir: "dist" },
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./src/test-setup.ts"],
    include: ["src/**/*.test.{ts,tsx}"],
  },
});
