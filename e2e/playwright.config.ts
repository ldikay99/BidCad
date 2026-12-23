import { defineConfig, devices } from "@playwright/test";

// Port block reserved for BidCad (REGLAS D-08): web preview / E2E = 47311. Override per run with
// BIDCAD_PREVIEW_PORT (and BIDCAD_CSP_PORT for the strict-CSP server) when another instance is running.
const port = (name: string, fallback: number): number => {
  const value = Number(process.env[name]);
  return Number.isInteger(value) && value > 0 && value < 65536 ? value : fallback;
};
const PORT = port("BIDCAD_PREVIEW_PORT", 47311);
const CSP_PORT = port("BIDCAD_CSP_PORT", 47313);
const ORIGIN = `http://127.0.0.1:${PORT}`;
const CSP_ORIGIN = `http://127.0.0.1:${CSP_PORT}`;

export default defineConfig({
  testDir: "./specs",
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 60_000,
  // The whole run is bounded so a stuck browser fails the run instead of hanging it.
  globalTimeout: 140 * 60_000,
  expect: { timeout: 5_000 },
  reporter: [["list"]],
  outputDir: "./test-results",
  use: {
    baseURL: ORIGIN,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    video: "off",
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    colorScheme: "dark",
    locale: "en-US",
    timezoneId: "UTC",
    reducedMotion: "reduce",
  },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "firefox", use: { ...devices["Desktop Firefox"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"] } },
  ],
  webServer: [
    {
      // The production bundle, served by the preview server with the same headers as production.
      command: "pnpm --filter web build && pnpm --filter web preview",
      url: ORIGIN,
      reuseExistingServer: false,
      // It builds first, which takes its time on a busy machine.
      timeout: 600_000,
      gracefulShutdown: { signal: "SIGTERM", timeout: 5_000 },
    },
    {
      // The same bundle behind the strict Content-Security-Policy of an embedding host (started after the
      // build above, which produces apps/web/dist).
      command: "node support/csp-server.ts",
      url: `${CSP_ORIGIN}/healthz`,
      env: { BIDCAD_CSP_PORT: String(CSP_PORT) },
      reuseExistingServer: false,
      timeout: 30_000,
      gracefulShutdown: { signal: "SIGTERM", timeout: 5_000 },
    },
  ],
});
