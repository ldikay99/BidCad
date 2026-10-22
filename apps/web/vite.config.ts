import { bidcadWorkbench } from "@bidcad/workbench/vite";
import babel from "@rolldown/plugin-babel";
import react, { reactCompilerPreset } from "@vitejs/plugin-react";
import { playwright } from "@vitest/browser-playwright";
import { defineConfig } from "vitest/config";

/**
 * Cross-origin isolation is required for SharedArrayBuffer (engine worker + wasm threads). Dev and
 * preview must not be weaker than production.
 */
const isolationHeaders = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
  "Cross-Origin-Resource-Policy": "same-origin",
};

/** Port block reserved for BidCad (REGLAS D-08); override per run with BIDCAD_WEB_PORT / BIDCAD_PREVIEW_PORT. */
const port = (name: string, fallback: number): number => {
  const value = Number(process.env[name]);
  return Number.isInteger(value) && value > 0 && value < 65536 ? value : fallback;
};

export default defineConfig({
  plugins: [bidcadWorkbench(), react(), babel({ presets: [reactCompilerPreset()] })],
  server: {
    host: "127.0.0.1",
    port: port("BIDCAD_WEB_PORT", 47310),
    strictPort: true,
    headers: isolationHeaders,
  },
  preview: {
    host: "127.0.0.1",
    port: port("BIDCAD_PREVIEW_PORT", 47311),
    strictPort: true,
    headers: isolationHeaders,
  },
  worker: { format: "es" },
  assetsInclude: ["**/*.wasm"],
  build: { target: "es2023" },
  test: {
    maxWorkers: 2,
    projects: [
      {
        extends: true,
        test: {
          name: "unit",
          environment: "node",
          include: ["src/**/*.test.{ts,tsx}"],
          exclude: ["src/**/*.browser.test.{ts,tsx}"],
        },
      },
      {
        extends: true,
        test: {
          name: "browser",
          include: ["src/**/*.browser.test.{ts,tsx}"],
          setupFiles: ["./test/setup.browser.ts"],
          browser: {
            enabled: true,
            headless: true,
            screenshotFailures: false,
            provider: playwright(),
            instances: [{ browser: "chromium" }],
          },
        },
      },
    ],
  },
});
