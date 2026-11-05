import { existsSync, realpathSync } from "node:fs";
import { dirname } from "node:path";
import babel from "@rolldown/plugin-babel";
import react, { reactCompilerPreset } from "@vitejs/plugin-react";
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

export default defineConfig({
  server: { fs: { allow: fsAllow } },
  plugins: [react(), babel({ presets: [reactCompilerPreset()] })],
  test: {
    maxWorkers: 2,
    globals: true,
    projects: [
      {
        extends: true,
        test: {
          name: "unit",
          environment: "node",
          include: ["src/**/*.test.{ts,tsx}"],
          exclude: ["src/**/*.browser.test.tsx"],
        },
      },
      {
        extends: true,
        test: {
          name: "browser",
          include: ["src/**/*.browser.test.tsx"],
          setupFiles: ["./test/setup.browser.ts"],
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
