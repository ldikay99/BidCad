import { existsSync, realpathSync } from "node:fs";
import { dirname } from "node:path";
import { bidcadWorkbench } from "@bidcad/workbench/vite";
import babel from "@rolldown/plugin-babel";
import react, { reactCompilerPreset } from "@vitejs/plugin-react";
import { playwright } from "@vitest/browser-playwright";
import { defineConfig } from "vitest/config";
import { compilerSkips } from "./vite/compiler.ts";
import { bidcadServiceWorker } from "./vite/pwa.ts";

// pnpm's global virtual store keeps package files outside the checkout; allow that directory.
const workspaceRoot = (() => {
  let dir = process.cwd();
  while (!existsSync(`${dir}/pnpm-workspace.yaml`) && dirname(dir) !== dir) dir = dirname(dir);
  return dir;
})();
const linkedStore = (() => {
  // With pnpm's global virtual store, package files live outside the checkout (…/store/<v>/links/…).
  const real = realpathSync(`${workspaceRoot}/node_modules/typescript`);
  const at = real.indexOf("/links/");
  return at >= 0 ? real.slice(0, at + "/links".length) : realpathSync(`${workspaceRoot}/node_modules`);
})();
const fsAllow = [workspaceRoot, linkedStore];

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
  plugins: [
    bidcadWorkbench(),
    react(),
    babel({ presets: [reactCompilerPreset()], exclude: [...compilerSkips] }),
    bidcadServiceWorker(),
  ],
  server: {
    fs: { allow: fsAllow },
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
  build: {
    target: "es2023",
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            // Everything third-party that the first screen needs in one file.
            { name: "vendor", tags: ["$initial"], test: /[\\/]node_modules[\\/]/, priority: 2 },
            // And the rest of the first screen's own code next to the entry.
            { name: "app", tags: ["$initial"], priority: 1 },
          ],
        },
      },
    },
  },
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
          // Several test runs share this machine (agents' worktrees, the gate): the browser server takes the
          // next free port instead of failing when the default one is busy.
          api: { strictPort: false },
          browser: {
            enabled: true,
            headless: true,
            screenshotFailures: false,
            // Locale and viewport are pinned (as in e2e/playwright.config.ts) so results never depend on the
            // machine or on the phone-sized default viewport; specs that need another language or size set it.
            viewport: { width: 1440, height: 900 },
            provider: playwright({ contextOptions: { locale: "en-US" } }),
            instances: [{ browser: "chromium" }],
          },
        },
      },
    ],
  },
});
