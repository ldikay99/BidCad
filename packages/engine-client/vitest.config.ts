import { existsSync, realpathSync } from "node:fs";
import { dirname } from "node:path";
import { playwright } from "@vitest/browser-playwright";
import { defineConfig } from "vitest/config";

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

// The browser tests run the real engine: build it first with `cargo xtask wasm --dev` (the
// development build answers the crash test hook).
export default defineConfig({
  server: { fs: { allow: fsAllow } },
  // The bundled fonts are served at `/fonts/` as the app serves them (font loader tests).
  publicDir: `${workspaceRoot}/apps/web/public`,
  test: {
    maxWorkers: 2,
    projects: [
      {
        extends: true,
        test: {
          name: "unit",
          environment: "node",
          // Some unit tests await real file reads and timers; a busy shared machine can stretch them past 5 s.
          testTimeout: 20_000,
          include: ["test/**/*.test.ts"],
          exclude: ["test/**/*.browser.test.ts"],
        },
      },
      {
        extends: true,
        // As the app is served: only then the page and its worker share memory (`EngineClient.stop`).
        server: {
          headers: {
            "Cross-Origin-Opener-Policy": "same-origin",
            "Cross-Origin-Embedder-Policy": "require-corp",
          },
        },
        test: {
          name: "browser",
          include: ["test/**/*.browser.test.ts"],
          testTimeout: 60_000,
          hookTimeout: 60_000,
          // Several test runs share this machine (agents' worktrees, the gate): the browser server takes the
          // next free port instead of failing when the default one is busy.
          api: { strictPort: false },
          browser: {
            enabled: true,
            headless: true,
            screenshotFailures: false,
            // Pinned so results never depend on the machine locale (specs that need another language set it themselves).
            provider: playwright({ contextOptions: { locale: "en-US" } }),
            instances: [{ browser: "chromium" }],
          },
        },
      },
    ],
  },
});
