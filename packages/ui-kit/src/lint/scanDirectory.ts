import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { type CspViolation, formatCspViolations, scanSourceForCspHazards } from "./cspSafe.ts";
import {
  formatViolations,
  type NativeControlViolation,
  scanSourceForNativeControls,
} from "./nativeControls.ts";

export interface ScanOptions {
  /** Directory names to skip. Default: node_modules, dist, build, coverage, test-results. */
  skipDirs?: readonly string[];
  /** File name patterns to skip. Default: test and spec files, declaration files. */
  skipFiles?: readonly RegExp[];
}

const DEFAULT_SKIP_DIRS = ["node_modules", "dist", "build", "coverage", "test-results", ".vite"];
const DEFAULT_SKIP_FILES = [/\.(browser\.)?(test|spec)\.[cm]?[jt]sx?$/, /\.d\.ts$/];

type Scanner<T> = (source: string, file: string) => T[];

function walk<T>(dir: string, root: string, options: ScanOptions, scan: Scanner<T>, out: T[]): void {
  const skipDirs = options.skipDirs ?? DEFAULT_SKIP_DIRS;
  const skipFiles = options.skipFiles ?? DEFAULT_SKIP_FILES;
  for (const name of readdirSync(dir).sort()) {
    const path = join(dir, name);
    const stat = statSync(path);
    if (stat.isDirectory()) {
      if (!skipDirs.includes(name)) walk(path, root, options, scan, out);
    } else if (/\.[cm]?[jt]sx?$/.test(name) && !skipFiles.some((pattern) => pattern.test(name))) {
      out.push(...scan(readFileSync(path, "utf8"), relative(root, path)));
    }
  }
}

/** Scans every source file under `dir` (tests excluded) and returns the violations. */
export function findNativeControlViolations(
  dir: string,
  options: ScanOptions = {},
): NativeControlViolation[] {
  const out: NativeControlViolation[] = [];
  walk(dir, dir, options, scanSourceForNativeControls, out);
  return out;
}

/** Throws with a readable list when `dir` contains a native control or a native tooltip. */
export function assertNoNativeControlsInSources(dir: string, options: ScanOptions = {}): void {
  const violations = findNativeControlViolations(dir, options);
  if (violations.length > 0) {
    throw new Error(`Native controls found (R-40):\n${formatViolations(violations)}`);
  }
}

/**
 * Scans every source file under `dir` (tests excluded) for what a strict content security policy cannot
 * live with: Radix `Dialog.Overlay`, Radix `Select`, modal Radix menus and `react-remove-scroll`.
 */
export function findCspViolations(dir: string, options: ScanOptions = {}): CspViolation[] {
  const out: CspViolation[] = [];
  walk(dir, dir, options, scanSourceForCspHazards, out);
  return out;
}

/** Throws with a readable list when `dir` uses a primitive that injects inline styles. */
export function assertCspSafeSources(dir: string, options: ScanOptions = {}): void {
  const violations = findCspViolations(dir, options);
  if (violations.length > 0) {
    throw new Error(`Primitives that need inline styles found (CSP):\n${formatCspViolations(violations)}`);
  }
}
