import { existsSync, realpathSync } from "node:fs";
import { dirname } from "node:path";
import babel from "@rolldown/plugin-babel";
import react, { reactCompilerPreset } from "@vitejs/plugin-react";
import { playwright } from "@vitest/browser-playwright";
import { defineConfig } from "vitest/config";
import { bidcadWorkbench } from "./vite/index.ts";
import { wasmAsFile } from "./vite/wasmAsset.ts";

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
 * `vite build --mode lib` produces the library: one ES module (React stays external; the UI kit, the
 * catalogs and Radix are bundled), one `style.css` and, through `tsc -p tsconfig.dts.json`, the
 * declarations. Every other mode is the test setup.
 */
export default defineConfig(({ mode }) => ({
  server: { fs: { allow: fsAllow } },
  plugins: [
    bidcadWorkbench(),
    react(),
    babel({ presets: [reactCompilerPreset()] }),
    ...(mode === "lib" ? [wasmAsFile()] : []),
  ],
  // Library files find each other relative to themselves, wherever the host serves them.
  ...(mode === "lib" ? { base: "./" } : {}),
  // The engine worker is its own same-origin module file (never a blob: worker).
  worker: { format: "es", plugins: () => (mode === "lib" ? [wasmAsFile()] : []) },
  build:
    mode === "lib"
      ? {
          target: "es2023",
          outDir: "dist",
          emptyOutDir: true,
          sourcemap: true,
          cssCodeSplit: false,
          cssTarget: "chrome111",
          lib: { entry: "src/lib.ts", formats: ["es"], fileName: "index", cssFileName: "style" },
          rolldownOptions: {
            external: [/^react($|\/)/, /^react-dom($|\/)/],
          },
        }
      : {},
  // Found late (lazy panels), it would make the test server reload in the middle of a run.
  optimizeDeps: { include: ["zustand/react/shallow"] },
  test: {
    maxWorkers: 2,
    projects: [
      {
        extends: true,
        test: {
          name: "unit",
          environment: "node",
          include: ["src/**/*.test.{ts,tsx}", "vite/**/*.test.ts"],
          exclude: ["src/**/*.browser.test.{ts,tsx}"],
        },
      },
      {
        extends: true,
        test: {
          name: "browser",
          include: ["src/**/*.browser.test.{ts,tsx}"],
          // A test may chain several 15 s waits on the real engine; on a busy shared machine the 15 s default for a
          // whole browser test is too short (same allowance as engine-client's browser tests).
          testTimeout: 60_000,
          hookTimeout: 60_000,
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
}));
