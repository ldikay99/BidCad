import { describe, expect, it } from "vitest";
import { type BuiltFile, buildPrecacheManifest, isLatinFont, urlOf } from "./manifest.ts";

const file = (path: string, content = path): BuiltFile => ({ path, content });

const BUILD: BuiltFile[] = [
  file("index.html", "<html></html>"),
  file("assets/index-abc.js"),
  file("assets/index-abc.css"),
  file("assets/worker-def.js"),
  file("assets/bidcad_wasm_bg-123.wasm"),
  file("assets/index-abc.js.map"),
  file("assets/bidcad_wasm_render_bg-123.wasm"),
  file("assets/renderWorker-def.js"),
  file("assets/bidcad_wasm_trace_bg-123.wasm"),
  file("assets/cardWorker-def.js"),
  file("assets/videoWorker-def.js"),
  file("assets/bidcad_wasm_pdf_bg-123.wasm"),
  file("assets/pdfWorker-def.js"),
  file("brand/icon-192.png"),
  file("brand/manifest.webmanifest"),
  file("fonts/LiberationSans-Regular.ttf"),
  file("fonts/LiberationSans-Bold.ttf"),
  file("fonts/NotoSansSC-Regular.otf"),
  file("sw.js"),
  file("robots.txt"),
  file(".well-known/secret"),
];

describe("buildPrecacheManifest", () => {
  const manifest = buildPrecacheManifest(BUILD);

  it("precaches the shell, the bundler's assets (worker and wasm included) and the brand files", () => {
    expect(manifest.required).toEqual([
      "/assets/bidcad_wasm_bg-123.wasm",
      "/assets/index-abc.css",
      "/assets/index-abc.js",
      "/assets/worker-def.js",
      "/brand/icon-192.png",
      "/brand/manifest.webmanifest",
      "/",
    ]);
  });

  it("precaches only the startup fonts, as optional files", () => {
    expect(manifest.optional).toEqual(["/fonts/LiberationSans-Regular.ttf"]);
  });

  it("leaves out the worker itself, source maps and anything else", () => {
    const all = [...manifest.required, ...manifest.optional];
    for (const skipped of [
      "/assets/bidcad_wasm_render_bg-123.wasm",
      "/assets/renderWorker-def.js",
      "/assets/bidcad_wasm_trace_bg-123.wasm",
      "/assets/cardWorker-def.js",
      "/assets/videoWorker-def.js",
      "/assets/bidcad_wasm_pdf_bg-123.wasm",
      "/assets/pdfWorker-def.js",
      "/sw.js",
      "/assets/index-abc.js.map",
      "/robots.txt",
      "/.well-known/secret",
    ]) {
      expect(all).not.toContain(skipped);
    }
  });

  it("changes its version when any precached file changes, and only then", () => {
    const same = buildPrecacheManifest([...BUILD].reverse());
    expect(same.version).toBe(manifest.version);
    const changed = buildPrecacheManifest(
      BUILD.map((f) => (f.path === "brand/icon-192.png" ? file(f.path, "new pixels") : f)),
    );
    expect(changed.version).not.toBe(manifest.version);
    const ignored = buildPrecacheManifest(
      BUILD.map((f) => (f.path === "robots.txt" ? file(f.path, "changed") : f)),
    );
    expect(ignored.version).toBe(manifest.version);
    expect(manifest.version).toMatch(/^[0-9a-f]{16}$/);
  });
});

describe("helpers", () => {
  it("tells Latin fonts from those of other scripts", () => {
    expect(isLatinFont("fonts/LiberationSans-Regular.ttf")).toBe(true);
    expect(isLatinFont("fonts/LiberationMono-Regular.ttf")).toBe(true);
    expect(isLatinFont("fonts/LiberationSans-Bold.ttf")).toBe(false);
    expect(isLatinFont("fonts/NotoSansSC-Regular.otf")).toBe(false);
    expect(isLatinFont("fonts/NotoSansArabic-Regular.ttf")).toBe(false);
    expect(isLatinFont("assets/x-latin.woff2")).toBe(false);
  });

  it("serves index.html at the root", () => {
    expect(urlOf("index.html")).toBe("/");
    expect(urlOf("assets/a.js")).toBe("/assets/a.js");
  });
});
