import babel from "@rolldown/plugin-babel";
import react, { reactCompilerPreset } from "@vitejs/plugin-react";
import { playwright } from "@vitest/browser-playwright";
import { defineConfig } from "vitest/config";
import { bidcadWorkbench } from "./vite/index.ts";
import { wasmAsFile } from "./vite/wasmAsset.ts";

/**
 * `vite build --mode lib` produces the library: one ES module (React stays external; the UI kit, the
 * catalogs and Radix are bundled), one `style.css` and, through `tsc -p tsconfig.dts.json`, the
 * declarations. Every other mode is the test setup.
 */
export default defineConfig(({ mode }) => ({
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
}));
