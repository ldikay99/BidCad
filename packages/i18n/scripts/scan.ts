import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

/** Repository root (`packages/i18n/scripts` is three levels below it). */
export const REPO_ROOT = resolve(here, "..", "..", "..");
export const CATALOG_DIR = resolve(here, "..", "catalogs");
export const KEYS_FILE = resolve(here, "..", "src", "keys.gen.ts");

/** Source folders whose `t(...)` / `tp(...)` calls make up the key set. */
export const SCAN_ROOTS = [
  join(REPO_ROOT, "apps/web/src"),
  join(REPO_ROOT, "packages/workbench/src"),
  join(REPO_ROOT, "packages/ui-kit/src"),
];

export interface ScanResult {
  /** Sorted English sources used with `t("...")`. */
  messages: string[];
  /** Sorted English `singular|plural` sources used with `tp("...", n)`. */
  plurals: string[];
  /** Calls that cannot be extracted (dynamic keys) and malformed plural sources. */
  errors: string[];
}

const LITERAL_CALL = /(?<![\w$.])(t|tp)\(\s*("(?:[^"\\\n]|\\.)*")/g;
const DYNAMIC_CALL = /(?<![\w$.])(?:t|tp)\(\s*[^"\s)]/g;
const SOURCE_FILE = /\.(ts|tsx)$/;
const SKIPPED = /(\.test\.|\.browser\.test\.|\.gen\.|\.d\.ts$)/;

function walk(dir: string, files: string[]): void {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "node_modules" || entry.name === "dist") continue;
    const path = join(dir, entry.name);
    if (entry.isDirectory()) walk(path, files);
    else if (SOURCE_FILE.test(entry.name) && !SKIPPED.test(entry.name)) files.push(path);
  }
}

function lineOf(text: string, index: number): number {
  let line = 1;
  for (let i = 0; i < index; i++) if (text.charCodeAt(i) === 10) line++;
  return line;
}

export function scanSources(roots: readonly string[] = SCAN_ROOTS): ScanResult {
  const files: string[] = [];
  for (const root of roots) walk(root, files);
  const messages = new Set<string>();
  const plurals = new Set<string>();
  const errors: string[] = [];
  for (const file of files.sort()) {
    const text = readFileSync(file, "utf8");
    const where = (index: number) => `${relative(REPO_ROOT, file)}:${lineOf(text, index)}`;
    for (const match of text.matchAll(LITERAL_CALL)) {
      const [, fn, literal] = match;
      if (fn === undefined || literal === undefined) continue;
      const key = JSON.parse(literal) as string;
      if (fn === "t") {
        messages.add(key);
      } else if (!key.includes("|") || !key.includes("{n}")) {
        errors.push(
          `${where(match.index)}: plural source must be "singular|plural" and contain {n}: ${literal}`,
        );
      } else {
        plurals.add(key);
      }
    }
    for (const match of text.matchAll(DYNAMIC_CALL)) {
      errors.push(`${where(match.index)}: t()/tp() needs a string literal as its first argument`);
    }
  }
  return { messages: [...messages].sort(), plurals: [...plurals].sort(), errors };
}
