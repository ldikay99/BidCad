// Deterministic size budgets of the production build (`pnpm --filter web build`): the engine wasm (raw,
// gzip, brotli) and the JavaScript and CSS the browser downloads, per chunk. Same input, same numbers:
// this is the hard check the quality gate runs after the web build.
//
// Usage: node perf/sizes.ts [--dist apps/web/dist] [--record] [--json <file>] [--quiet]
//   --record   write the measured values into perf/budgets.json as the new baselines (budgets unchanged)
//   --json     also write the measurements (with every chunk) to <file>
// Exit code: 0 when every size is within budget, 1 when one is over (or missing), 2 on a usage error.

import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { brotliCompressSync, constants, gzipSync } from "node:zlib";
import { type Measured, ROOT, readBudgets, recordBaselines, table, verdicts, writeBudgets } from "./lib.ts";

export interface Chunk {
  readonly file: string;
  /** The file name without its content hash (`index`, `worker`, `LayerManagerDialog`, ...). */
  readonly name: string;
  readonly role:
    | "entry"
    | "initial"
    | "worker"
    | "render-js"
    | "card-js"
    | "pdf-js"
    | "route"
    | "lazy"
    | "css"
    | "wasm"
    | "render-wasm"
    | "card-wasm"
    | "pdf-wasm";
  readonly raw: number;
  readonly gzip: number;
  readonly brotli: number;
}

export interface SizeReport {
  readonly measured: Measured[];
  readonly chunks: Chunk[];
  /** The wasm in the build is a development build (test hooks, no wasm-opt): its sizes mean nothing. */
  readonly devWasm: boolean;
}

/**
 * Chunks that are not dialogs: the router and the query client, loaded only for a page other than the
 * workbench (`apps/web/src/app/Shell.tsx`). They are measured on their own so that `size.js.lazy.max.gzip`
 * keeps meaning "the largest dialog".
 */
const ROUTE_CHUNKS: ReadonlySet<string> = new Set(["App"]);

/** The path tracer of realistic renders: a module and a worker of its own, fetched with the first render. */
const RENDER_WASM = "bidcad_wasm_render_bg";
const RENDER_WORKER = "renderWorker";
/** The same for pictures on the graphics card. */
const CARD_WASM = "bidcad_wasm_trace_bg";
const CARD_WORKER = "cardWorker";
/** The reader of PDF plans, fetched with the first one that is opened. */
const PDF_WASM = "bidcad_wasm_pdf_bg";
const PDF_WORKER = "pdfWorker";

const gz = (b: Buffer): number => gzipSync(b, { level: 9 }).length;
const br = (b: Buffer): number =>
  brotliCompressSync(b, {
    params: {
      [constants.BROTLI_PARAM_QUALITY]: 11,
      [constants.BROTLI_PARAM_SIZE_HINT]: b.length,
    },
  }).length;

/** `LayerManagerDialog-fN04E5zo.js` -> `LayerManagerDialog`. */
export function chunkName(file: string): string {
  return file.replace(/-[\w-]{8}\.(js|css|wasm)$/, "").replace(/\.(js|css|wasm)$/, "");
}

/** The scripts `index.html` loads before the app runs: the entry module and its modulepreloads. */
export function initialScripts(html: string): { entry: string | null; preloads: string[] } {
  const entry = /<script[^>]*type="module"[^>]*src="\/assets\/([^"]+\.js)"/.exec(html)?.[1] ?? null;
  const preloads = [...html.matchAll(/<link[^>]*rel="modulepreload"[^>]*href="\/assets\/([^"]+\.js)"/g)]
    .map((m) => m[1])
    .filter((f): f is string => f !== undefined);
  return { entry, preloads };
}

export function measureDist(dist: string): SizeReport {
  const assets = join(dist, "assets");
  const html = readFileSync(join(dist, "index.html"), "utf8");
  const { entry, preloads } = initialScripts(html);
  if (entry === null) throw new Error(`no entry script in ${join(dist, "index.html")}`);
  const chunks: Chunk[] = [];
  let devWasm = false;
  for (const file of readdirSync(assets).sort()) {
    const path = join(assets, file);
    if (!statSync(path).isFile()) continue;
    const ext = file.slice(file.lastIndexOf("."));
    if (![".js", ".css", ".wasm"].includes(ext)) continue;
    const bytes = readFileSync(path);
    const name = chunkName(file);
    const role: Chunk["role"] =
      ext === ".wasm"
        ? name === RENDER_WASM
          ? "render-wasm"
          : name === CARD_WASM
            ? "card-wasm"
            : name === PDF_WASM
              ? "pdf-wasm"
              : "wasm"
        : ext === ".css"
          ? "css"
          : file === entry
            ? "entry"
            : preloads.includes(file)
              ? "initial"
              : name === "worker"
                ? "worker"
                : name === RENDER_WORKER
                  ? "render-js"
                  : name === CARD_WORKER
                    ? "card-js"
                    : name === PDF_WORKER
                      ? "pdf-js"
                      : ROUTE_CHUNKS.has(name)
                        ? "route"
                        : "lazy";
    // Development engines export the test hooks (`loseGpu`); release engines never do.
    const dev = role === "wasm" && bytes.includes("loseGpu");
    if (dev) devWasm = true;
    // A development engine is not judged: skip compressing it (brotli 11 of 24 MB takes most of a minute).
    chunks.push({
      file,
      name,
      role,
      raw: bytes.length,
      gzip: dev ? 0 : gz(bytes),
      brotli: ext === ".wasm" && !dev ? br(bytes) : 0,
    });
  }
  const sum = (list: readonly Chunk[], key: "raw" | "gzip" | "brotli"): number =>
    list.reduce((total, c) => total + c[key], 0);
  const of = (...roles: Chunk["role"][]): Chunk[] => chunks.filter((c) => roles.includes(c.role));
  const wasm = of("wasm");
  const lazy = of("lazy");
  const render = of("render-wasm");
  const card = of("card-wasm");
  const pdf = of("pdf-wasm");
  const largestLazy = [...lazy].sort((a, b) => b.gzip - a.gzip)[0];
  const measured: Measured[] = [
    { id: "size.wasm.raw", value: sum(wasm, "raw") },
    { id: "size.wasm.gzip", value: sum(wasm, "gzip") },
    { id: "size.wasm.brotli", value: sum(wasm, "brotli") },
    {
      id: "size.render.wasm.raw",
      value: sum(render, "raw"),
      detail: "not in the first download",
    },
    { id: "size.render.wasm.gzip", value: sum(render, "gzip") },
    { id: "size.render.wasm.brotli", value: sum(render, "brotli") },
    { id: "size.render.js.gzip", value: sum(of("render-js"), "gzip") },
    { id: "size.card.wasm.raw", value: sum(card, "raw"), detail: "not in the first download" },
    { id: "size.card.wasm.gzip", value: sum(card, "gzip") },
    { id: "size.card.wasm.brotli", value: sum(card, "brotli") },
    { id: "size.card.js.gzip", value: sum(of("card-js"), "gzip") },
    { id: "size.pdf.wasm.raw", value: sum(pdf, "raw"), detail: "not in the first download" },
    { id: "size.pdf.wasm.gzip", value: sum(pdf, "gzip") },
    { id: "size.pdf.wasm.brotli", value: sum(pdf, "brotli") },
    { id: "size.pdf.js.gzip", value: sum(of("pdf-js"), "gzip") },
    {
      id: "size.js.initial.raw",
      value: sum(of("entry", "initial"), "raw"),
      detail: `${of("entry", "initial").length} files`,
    },
    { id: "size.js.initial.gzip", value: sum(of("entry", "initial"), "gzip") },
    { id: "size.js.entry.gzip", value: sum(of("entry"), "gzip") },
    { id: "size.js.worker.gzip", value: sum(of("worker"), "gzip") },
    {
      id: "size.js.lazy.max.gzip",
      value: largestLazy?.gzip ?? 0,
      ...(largestLazy ? { detail: largestLazy.name } : {}),
    },
    { id: "size.js.route.gzip", value: sum(of("route"), "gzip") },
    {
      id: "size.js.total.gzip",
      value: sum(of("entry", "initial", "worker", "render-js", "card-js", "pdf-js", "route", "lazy"), "gzip"),
    },
    { id: "size.css.gzip", value: sum(of("css"), "gzip") },
  ];
  return { measured, chunks, devWasm };
}

function arg(argv: readonly string[], name: string): string | undefined {
  const at = argv.indexOf(name);
  return at >= 0 ? argv[at + 1] : undefined;
}

function chunkTable(chunks: readonly Chunk[]): string {
  const order = {
    entry: 0,
    initial: 1,
    worker: 2,
    css: 3,
    wasm: 4,
    "render-wasm": 5,
    "render-js": 6,
    "card-wasm": 7,
    "card-js": 8,
    "pdf-wasm": 9,
    "pdf-js": 10,
    route: 11,
    lazy: 12,
  } as const;
  const rows = [...chunks].sort((a, b) => order[a.role] - order[b.role] || b.gzip - a.gzip);
  const kb = (n: number): string => `${(n / 1024).toFixed(1)} KB`.padStart(12);
  const lines = rows.map(
    (c) => `  ${c.role.padEnd(11)} ${c.name.padEnd(32)} raw ${kb(c.raw)}  gzip ${kb(c.gzip)}`,
  );
  return `${lines.join("\n")}\n`;
}

if (import.meta.main) {
  const argv = process.argv.slice(2);
  const dist = arg(argv, "--dist") ?? join(ROOT, "apps/web/dist");
  let report: SizeReport;
  try {
    report = measureDist(dist);
  } catch (e) {
    process.stderr.write(`perf sizes: ${String(e)}\nBuild first: pnpm --filter web build\n`);
    process.exit(2);
  }
  const budgets = readBudgets();
  // A development engine has no meaningful size: its rows are dropped (reported as SKIP below).
  const measured = report.devWasm
    ? report.measured.filter((m) => !m.id.startsWith("size.wasm."))
    : report.measured;
  const { rows } = verdicts(budgets, ["size"], measured);
  const shown = rows.map((r) =>
    report.devWasm && r.metric.id.startsWith("size.wasm.")
      ? {
          ...r,
          verdict: "SKIP-DEV" as const,
          detail: "development wasm in the build: run `cargo xtask wasm` first",
        }
      : r,
  );
  const failedReal = shown.some((r) => r.verdict === "FAIL" || r.verdict === "MISSING");
  if (!argv.includes("--quiet")) process.stdout.write(`Chunks of ${dist}:\n${chunkTable(report.chunks)}\n`);
  process.stdout.write(`Size budgets (${dist}):\n${table(shown)}`);
  const json = arg(argv, "--json");
  if (json !== undefined) writeFileSync(json, `${JSON.stringify(report, null, 2)}\n`);
  if (argv.includes("--record")) {
    writeBudgets(recordBaselines(budgets, measured));
    process.stdout.write("Baselines recorded in perf/budgets.json\n");
  }
  process.stdout.write(failedReal ? "SIZE BUDGETS: FAIL\n" : "SIZE BUDGETS: PASS\n");
  process.exit(failedReal ? 1 : 0);
}
