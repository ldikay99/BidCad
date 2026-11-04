import { defineConfig, devices } from "@playwright/test";

// The performance suite (scripts/perf.sh). It is separate from the E2E suite on purpose: the gate's
// Playwright run uses e2e/playwright.config.ts (testDir ./specs) and never sees these files; timings are
// only meaningful on a quiet machine, which perf.sh checks before running them.
//
// It serves the production build that perf.sh has just made (apps/web/dist) with the preview server, on
// the port block reserved for BidCad (override with BIDCAD_PREVIEW_PORT).
const port = (name: string, fallback: number): number => {
  const value = Number(process.env[name]);
  return Number.isInteger(value) && value > 0 && value < 65536 ? value : fallback;
};
const PORT = port("BIDCAD_PREVIEW_PORT", 47318);
const ORIGIN = `http://127.0.0.1:${PORT}`;

// The renderer runs on the machine's GPU, as for a person using BidCad (ANGLE over Vulkan). Headless
// Chromium otherwise rasterises WebGL in software (SwiftShader), which turns every frame of a large drawing
// into seconds of CPU work and measures the emulator, not BidCad. BIDCAD_PERF_GPU=software keeps the
// software path (machines without a usable GPU); the adapter in use is printed with the first-frame metric.
const GPU_ARGS =
  process.env.BIDCAD_PERF_GPU === "software"
    ? []
    : ["--use-angle=vulkan", "--enable-features=Vulkan", "--ignore-gpu-blocklist"];

export default defineConfig({
  testDir: ".",
  testMatch: /.*\.perf\.ts$/,
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 5 * 60_000,
  globalTimeout: 60 * 60_000,
  expect: { timeout: 10_000 },
  reporter: [["list"]],
  outputDir: "./test-results",
  use: {
    ...devices["Desktop Chrome"],
    baseURL: ORIGIN,
    trace: "off",
    screenshot: "off",
    video: "off",
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    colorScheme: "dark",
    locale: "en-US",
    timezoneId: "UTC",
    // Cold starts are measured without the service worker's cache (and the probe's worker route needs it off).
    serviceWorkers: "block",
    launchOptions: { args: GPU_ARGS },
  },
  projects: [{ name: "chromium" }],
  webServer: {
    command: "pnpm --filter web preview",
    url: ORIGIN,
    env: { BIDCAD_PREVIEW_PORT: String(PORT) },
    reuseExistingServer: false,
    timeout: 60_000,
    gracefulShutdown: { signal: "SIGTERM", timeout: 5_000 },
  },
});
