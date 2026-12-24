import { createHash } from "node:crypto";
import type { PrecacheManifest } from "./core.ts";

/** A file of the production build, by its path below the output folder (`/` separators). */
export interface BuiltFile {
  path: string;
  /** The file's bytes (hashed into the version, so a changed file changes the build's cache). */
  content: Uint8Array | string;
}

/** Scripts of other writing systems: a font file that names one of these is not part of the Latin set. */

/** Files the worker never keeps: itself, source maps and anything that is not part of the shipped app. */
function excluded(path: string): boolean {
  return (
    path === "sw.js" ||
    path.endsWith(".map") ||
    path.endsWith(".LICENSE.txt") ||
    path.split("/").some((part) => part.startsWith("."))
  );
}

/**
 * Fonts precached for offline use: only the startup set the engine registers on every start (the regular
 * sans, serif and mono faces, marked `startup` in engine-client's `BUNDLED_FONTS`). Every other font
 * (other faces, other scripts, CJK) is fetched when a drawing needs it and cached at runtime.
 */
export const STARTUP_FONTS: readonly string[] = [
  "LiberationSans-Regular.ttf",
  "LiberationSerif-Regular.ttf",
  "LiberationMono-Regular.ttf",
];

/** A font of the startup set: directly below `fonts/` and listed in `STARTUP_FONTS`. */
export function isLatinFont(path: string): boolean {
  if (!path.startsWith("fonts/")) return false;
  return STARTUP_FONTS.includes(path.slice("fonts/".length));
}

/**
 * Files used by few and only after a click (the path tracers of realistic renders, on the processor and on the
 * graphics card, the maker of videos and the reader of PDF plans, with their workers): the first download goes
 * without them, and the worker keeps them when they are first used.
 */
export function isOnDemand(path: string): boolean {
  return /^assets\/(bidcad_wasm_render|renderWorker|bidcad_wasm_trace|cardWorker|videoWorker|bidcad_wasm_pdf|pdfWorker)[-_.]/.test(
    path,
  );
}

/** The URL a built file is served at. `index.html` is the shell, served at `/`. */
export function urlOf(path: string): string {
  return path === "index.html" ? "/" : `/${path}`;
}

/**
 * What the worker precaches for a build: the shell (`index.html` as `/`), everything the bundler emitted
 * (scripts, styles, the engine's worker and wasm, images), the brand icons and the web app manifest as
 * required files; the Latin fonts as optional ones. Fonts of other scripts are fetched when used (and kept
 * by the worker then), and so are the path tracers (`isOnDemand`). The version hashes every precached file.
 */
export function buildPrecacheManifest(files: readonly BuiltFile[]): PrecacheManifest {
  const required: string[] = [];
  const optional: string[] = [];
  const hash = createHash("sha256");
  for (const file of [...files].sort((a, b) => a.path.localeCompare(b.path))) {
    if (excluded(file.path) || isOnDemand(file.path)) continue;
    const isShell = file.path === "index.html";
    const required_ = isShell || file.path.startsWith("assets/") || file.path.startsWith("brand/");
    const optional_ = isLatinFont(file.path);
    if (!required_ && !optional_) continue;
    (required_ ? required : optional).push(urlOf(file.path));
    hash.update(file.path);
    hash.update("\0");
    hash.update(file.content);
    hash.update("\0");
  }
  return { version: hash.digest("hex").slice(0, 16), required, optional };
}
