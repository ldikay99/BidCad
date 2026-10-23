import { createHash } from "node:crypto";
import type { PrecacheManifest } from "./core.ts";

/** A file of the production build, by its path below the output folder (`/` separators). */
export interface BuiltFile {
  path: string;
  /** The file's bytes (hashed into the version, so a changed file changes the build's cache). */
  content: Uint8Array | string;
}

/** Scripts of other writing systems: a font file that names one of these is not part of the Latin set. */
const OTHER_SCRIPTS = [
  "latin-ext",
  "cyrillic",
  "greek",
  "vietnamese",
  "arabic",
  "hebrew",
  "thai",
  "devanagari",
  "cjk",
  "hangul",
  "japanese",
  "korean",
  "chinese",
  "symbols",
  "emoji",
];

/** Files the worker never keeps: itself, source maps and anything that is not part of the shipped app. */
function excluded(path: string): boolean {
  return (
    path === "sw.js" ||
    path.endsWith(".map") ||
    path.endsWith(".LICENSE.txt") ||
    path.split("/").some((part) => part.startsWith("."))
  );
}

/** A font of the Latin set: below `fonts/`, and not named after another script. */
export function isLatinFont(path: string): boolean {
  if (!path.startsWith("fonts/")) return false;
  const name = path.slice("fonts/".length).toLowerCase();
  return !OTHER_SCRIPTS.some((script) => name.includes(script));
}

/** The URL a built file is served at. `index.html` is the shell, served at `/`. */
export function urlOf(path: string): string {
  return path === "index.html" ? "/" : `/${path}`;
}

/**
 * What the worker precaches for a build: the shell (`index.html` as `/`), everything the bundler emitted
 * (scripts, styles, the engine's worker and wasm, images), the brand icons and the web app manifest as
 * required files; the Latin fonts as optional ones. Fonts of other scripts are fetched when used (and kept
 * by the worker then). The version hashes every precached file.
 */
export function buildPrecacheManifest(files: readonly BuiltFile[]): PrecacheManifest {
  const required: string[] = [];
  const optional: string[] = [];
  const hash = createHash("sha256");
  for (const file of [...files].sort((a, b) => a.path.localeCompare(b.path))) {
    if (excluded(file.path)) continue;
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
