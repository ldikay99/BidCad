// Translation memory for the BidCad UI catalogs.
//
// The memory holds the 15 migrated source-repository translations as `memory/<lang>.json`, each an object
// `{ "<context>|<English source>": "<translation>" }`. Contexts are "" (ordinary label), "menu" (menu heading)
// and "@plural" (plural row: the translation holds the CLDR forms separated by "|", as in the source).
//
// Usage:
//   node scripts/memory.ts import <dir>   # one-shot migration from the source TSV catalogs (maintainers)
//   node scripts/memory.ts check          # memory:check: parse, forbidden tokens, empty values, canonical form
//
// `suggest(lang, englishSource, context?)` is the runtime-free helper for catalog work: it pre-fills a
// translation from memory. It never writes anything.
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const MEMORY_DIR = fileURLToPath(new URL("../memory/", import.meta.url));

/** Source TSV base name (without `.tsv`) to BCP-47 code of the memory file. */
export const SOURCE_LANGUAGES: Readonly<Record<string, string>> = {
  ar: "ar",
  cs: "cs",
  de: "de",
  el: "el",
  es: "es",
  fr: "fr",
  hu: "hu",
  it: "it",
  ko: "ko",
  pt_br: "pt-BR",
  ru: "ru",
  sv: "sv",
  tr: "tr",
  uk: "uk",
  zh: "zh-Hans",
};

export const MEMORY_LANGUAGES: readonly string[] = Object.values(SOURCE_LANGUAGES);

export const CONTEXTS: readonly string[] = ["", "menu", "@plural"];

/**
 * Repository-root denylist of forbidden tokens (product, vendor, community and AI-tool names). Shared with
 * `cargo xtask branding`, which is the single source of truth: this file is never copied into the script.
 */
export const DENYLIST_PATH = fileURLToPath(new URL("../../../xtask/branding-denylist.txt", import.meta.url));

let brandingCache: readonly RegExp[] | undefined;

/** Parses denylist text: one case-insensitive regular expression per line, `#` comments and blank lines ignored. */
export function parseBrandingDenylist(text: string): RegExp[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== "" && !line.startsWith("#"))
    .map((line) => new RegExp(line, "i"));
}

/** The compiled branding denylist, loaded once from `DENYLIST_PATH`. */
export function brandingPatterns(): readonly RegExp[] {
  brandingCache ??= parseBrandingDenylist(readFileSync(DENYLIST_PATH, "utf8"));
  return brandingCache;
}

/** Web addresses and bare domains. */
const LOCATOR = /https?:\/\/|www\.|\b[a-z0-9-]+\.(?:com|org|net|io|dev|app|ai)\b/i;
/** English-side metadata of the source product: contributor and credit lists, version-control history, licence notices. */
const ENGLISH_METADATA: ReadonlyArray<readonly [string, RegExp]> = [
  ["contributors", /contributor/i],
  ["credits", /\bcredits?\b/i],
  ["version-control", /\bcommits?\b/i],
  ["licence", /licen[cs]e|\bMIT\b|\bApache\b/],
];

/**
 * Returns the reason a text must not enter the memory, or undefined when it is clean.
 * `side` tells whether the text is the English source (metadata rules apply) or a translation.
 */
export function forbiddenReason(text: string, side: "source" | "translation"): string | undefined {
  if (brandingPatterns().some((pattern) => pattern.test(text))) return "product-name";
  if (LOCATOR.test(text)) return "website";
  if (side === "source") {
    for (const [reason, pattern] of ENGLISH_METADATA) if (pattern.test(text)) return reason;
  }
  return undefined;
}

export function memoryKey(context: string, englishSource: string): string {
  return `${context}|${englishSource.normalize("NFC").trim()}`;
}

export interface ImportReport {
  readonly lang: string;
  /** Data rows read (blank and `#` lines excluded). */
  readonly rows: number;
  readonly kept: number;
  /** Dropped rows by reason (product name, website, contributors, ...). */
  readonly dropped: Readonly<Record<string, number>>;
  /** Rows with the wrong column count, an unknown context or an empty key/value. */
  readonly malformed: readonly string[];
  /** Identical (context, key) rows collapsed to one. */
  readonly duplicates: number;
  /** Same (context, key) with different translations: the longest translation is kept. */
  readonly conflicts: number;
  readonly entries: Readonly<Record<string, string>>;
}

/** Parses one source TSV (`context<TAB>English<TAB>translation`) into memory entries. Pure; no I/O. */
export function importTsv(text: string, lang: string): ImportReport {
  const entries = new Map<string, string>();
  const dropped: Record<string, number> = {};
  const malformed: string[] = [];
  let rows = 0;
  let duplicates = 0;
  let conflicts = 0;

  text.split(/\r?\n/).forEach((line, index) => {
    if (line.trim() === "" || line.startsWith("#")) return;
    rows += 1;
    const lineNo = index + 1;
    const fields = line.split("\t");
    if (fields.length !== 3) {
      malformed.push(`line ${lineNo}: ${fields.length} columns`);
      return;
    }
    const [context, english, translation] = fields as [string, string, string];
    if (!CONTEXTS.includes(context)) {
      malformed.push(`line ${lineNo}: unknown context "${context}"`);
      return;
    }
    const source = english.trim();
    const target = translation.trim();
    if (source === "" || target === "") {
      malformed.push(`line ${lineNo}: empty key or value`);
      return;
    }
    const reason = forbiddenReason(source, "source") ?? forbiddenReason(target, "translation");
    if (reason !== undefined) {
      dropped[reason] = (dropped[reason] ?? 0) + 1;
      return;
    }
    const key = memoryKey(context, source);
    const normalisedTarget = target.normalize("NFC");
    const existing = entries.get(key);
    if (existing === undefined) {
      entries.set(key, normalisedTarget);
    } else if (existing === normalisedTarget) {
      duplicates += 1;
    } else {
      conflicts += 1;
      if (normalisedTarget.length > existing.length) entries.set(key, normalisedTarget);
    }
  });

  return {
    lang,
    rows,
    kept: entries.size,
    dropped,
    malformed,
    duplicates,
    conflicts,
    entries: Object.fromEntries(sortedEntries(entries)),
  };
}

function sortedEntries(map: ReadonlyMap<string, string>): [string, string][] {
  return [...map.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
}

/** Canonical file content: sorted keys, 2-space JSON, trailing newline. */
export function renderMemory(entries: Readonly<Record<string, string>>): string {
  const sorted = Object.fromEntries(sortedEntries(new Map(Object.entries(entries))));
  return `${JSON.stringify(sorted, null, 2)}\n`;
}

// ---------------------------------------------------------------------------------------------------------------
// suggest
// ---------------------------------------------------------------------------------------------------------------

const caches = new Map<string, { exact: Map<string, string>; loose: Map<string, string | null> }>();

function loose(text: string): string {
  return text
    .normalize("NFC")
    .replace(/\s+/g, " ")
    .replace(/\.\.\./g, "…")
    .trim()
    .toLowerCase();
}

function loadMemory(lang: string) {
  const cached = caches.get(lang);
  if (cached) return cached;
  const exact = new Map<string, string>(
    Object.entries(
      JSON.parse(readFileSync(join(MEMORY_DIR, `${lang}.json`), "utf8")) as Record<string, string>,
    ),
  );
  // The loose index keeps only unambiguous matches: two different keys that loosen to the same text give null.
  const looseIndex = new Map<string, string | null>();
  for (const [key, value] of exact) {
    const bar = key.indexOf("|");
    const looseKey = `${key.slice(0, bar)}|${loose(key.slice(bar + 1))}`;
    const previous = looseIndex.get(looseKey);
    looseIndex.set(looseKey, previous === undefined || previous === value ? value : null);
  }
  const entry = { exact, loose: looseIndex };
  caches.set(lang, entry);
  return entry;
}

/**
 * Suggests a translation for an English source string from the translation memory, or undefined when the
 * memory has none. Tries the exact trimmed source first, then a loose match (whitespace collapsed, `...` as
 * the ellipsis character, case-insensitive) that is used only when it is unambiguous. Unknown languages
 * return undefined; the language is validated against the memory list before any file is read.
 */
export function suggest(lang: string, englishSource: string, context = ""): string | undefined {
  if (!MEMORY_LANGUAGES.includes(lang)) return undefined;
  if (!CONTEXTS.includes(context)) return undefined;
  const memory = loadMemory(lang);
  const exact = memory.exact.get(memoryKey(context, englishSource));
  if (exact !== undefined) return exact;
  return memory.loose.get(`${context}|${loose(englishSource)}`) ?? undefined;
}

// ---------------------------------------------------------------------------------------------------------------
// check
// ---------------------------------------------------------------------------------------------------------------

/** Returns the problems of one memory file's text (empty when clean). */
export function checkMemoryText(text: string, name: string): string[] {
  const problems: string[] = [];
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch (error) {
    return [`${name}: does not parse as JSON (${(error as Error).message})`];
  }
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    return [`${name}: top level must be an object`];
  }
  const entries = parsed as Record<string, unknown>;
  for (const [key, value] of Object.entries(entries)) {
    const bar = key.indexOf("|");
    const context = bar === -1 ? key : key.slice(0, bar);
    const english = bar === -1 ? "" : key.slice(bar + 1);
    if (bar === -1 || !CONTEXTS.includes(context))
      problems.push(`${name}: bad context in key ${JSON.stringify(key)}`);
    if (english.trim() === "" || english !== english.trim())
      problems.push(`${name}: bad source key ${JSON.stringify(key)}`);
    if (typeof value !== "string" || value.trim() === "") {
      problems.push(`${name}: empty or non-string value for ${JSON.stringify(key)}`);
    } else if (value !== value.trim()) {
      problems.push(`${name}: padded value for ${JSON.stringify(key)}`);
    }
    const sourceReason = forbiddenReason(english, "source");
    if (sourceReason !== undefined)
      problems.push(`${name}: forbidden source (${sourceReason}) ${JSON.stringify(key)}`);
    if (typeof value === "string") {
      const targetReason = forbiddenReason(value, "translation");
      if (targetReason !== undefined)
        problems.push(`${name}: forbidden translation (${targetReason}) for ${JSON.stringify(key)}`);
    }
  }
  if (problems.length === 0 && text !== renderMemory(entries as Record<string, string>)) {
    problems.push(`${name}: not in canonical form (sorted keys, 2-space JSON, trailing newline)`);
  }
  return problems;
}

/** Checks every memory file: all languages present, no stray files, each file clean. */
export function checkMemoryDir(dir: string): string[] {
  const problems: string[] = [];
  const files = readdirSync(dir).filter((name) => !name.startsWith("."));
  for (const lang of MEMORY_LANGUAGES) {
    if (!files.includes(`${lang}.json`)) problems.push(`missing memory/${lang}.json`);
  }
  for (const file of files) {
    if (!file.endsWith(".json") || !MEMORY_LANGUAGES.includes(file.slice(0, -".json".length))) {
      problems.push(`unexpected file memory/${file}`);
      continue;
    }
    problems.push(...checkMemoryText(readFileSync(join(dir, file), "utf8"), `memory/${file}`));
  }
  return problems;
}

// ---------------------------------------------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------------------------------------------

function runImport(sourceDir: string): number {
  let exitCode = 0;
  for (const [base, lang] of Object.entries(SOURCE_LANGUAGES)) {
    const file = join(sourceDir, `${base}.tsv`);
    if (!existsSync(file)) {
      process.stderr.write(`missing ${file}\n`);
      exitCode = 1;
      continue;
    }
    const report = importTsv(readFileSync(file, "utf8"), lang);
    writeFileSync(join(MEMORY_DIR, `${lang}.json`), renderMemory(report.entries));
    const dropped = Object.entries(report.dropped)
      .map(([reason, count]) => `${reason} ${count}`)
      .join(", ");
    process.stdout.write(
      `${lang}: rows ${report.rows}, kept ${report.kept}, dropped ${Object.values(report.dropped).reduce((a, b) => a + b, 0)}` +
        `${dropped ? ` (${dropped})` : ""}, malformed ${report.malformed.length}, duplicates ${report.duplicates}, conflicts ${report.conflicts}\n`,
    );
    for (const problem of report.malformed.slice(0, 5)) process.stderr.write(`  ${lang} ${problem}\n`);
  }
  return exitCode;
}

function runCheck(): number {
  const problems = checkMemoryDir(MEMORY_DIR);
  if (problems.length > 0) {
    process.stderr.write(`${problems.join("\n")}\n`);
    return 1;
  }
  process.stdout.write(`memory OK: ${MEMORY_LANGUAGES.length} languages\n`);
  return 0;
}

if (process.argv[1] !== undefined && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [command, argument] = process.argv.slice(2);
  if (command === "import" && argument !== undefined) process.exitCode = runImport(argument);
  else if (command === "check") process.exitCode = runCheck();
  else {
    process.stderr.write("usage: memory.ts import <dir-with-source-tsv> | check\n");
    process.exitCode = 2;
  }
}
