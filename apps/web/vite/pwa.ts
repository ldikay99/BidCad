import { readdirSync, readFileSync } from "node:fs";
import { join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { build, type Plugin, type ResolvedConfig } from "vite";
import { type BuiltFile, buildPrecacheManifest } from "../src/sw/manifest.ts";

const SW_SOURCE = fileURLToPath(new URL("../src/sw/sw.ts", import.meta.url));

function listFiles(dir: string): BuiltFile[] {
  const out: BuiltFile[] = [];
  const walk = (current: string) => {
    for (const entry of readdirSync(current, { withFileTypes: true })) {
      const full = join(current, entry.name);
      if (entry.isDirectory()) walk(full);
      else out.push({ path: relative(dir, full).split(sep).join("/"), content: readFileSync(full) });
    }
  };
  walk(dir);
  return out;
}

/**
 * The standalone app's service worker (production builds only). After the app is built it lists what was
 * produced (the shell, the bundler's assets including the engine's worker and wasm, the brand files and the
 * Latin fonts of `public/fonts`), then builds `src/sw/sw.ts` into `sw.js` with that list inside. The worker
 * is one classic script served from the app's own origin: it needs no inline code, no blob and no import,
 * so it runs under the same strict Content-Security-Policy as the rest of the app.
 */
export function bidcadServiceWorker(): Plugin {
  let config: ResolvedConfig;
  return {
    name: "bidcad:service-worker",
    apply: "build",
    configResolved(resolved) {
      config = resolved;
    },
    async closeBundle() {
      // Only the app build (not the worker sub-build, which has no index.html).
      const outDir = resolve(config.root, config.build.outDir);
      const files = listFiles(outDir);
      if (!files.some((f) => f.path === "index.html")) return;
      const manifest = buildPrecacheManifest(files);
      await build({
        configFile: false,
        root: config.root,
        logLevel: "warn",
        publicDir: false,
        define: { __BIDCAD_PRECACHE__: JSON.stringify(manifest) },
        build: {
          outDir,
          emptyOutDir: false,
          target: "es2023",
          minify: true,
          copyPublicDir: false,
          lib: { entry: SW_SOURCE, name: "BidCadServiceWorker", formats: ["iife"], fileName: () => "sw.js" },
        },
      });
    },
  };
}
