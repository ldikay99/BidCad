// Seeded synthetic DXF drawings for the performance suite. Nothing generated here is committed: the
// suite builds the drawing in memory (or into a scratch directory with the CLI below) every run, so the
// same seed and size always give byte-identical files.
//
// The drawing is a plain ASCII DXF (AC1015) with a LAYER table, three block definitions and a model space
// of mixed entities (lines, circles, arcs, light-weight polylines, text and block references) spread over a
// square whose side grows with the entity count, so the density stays the same at every size.
//
// CLI: node perf/gen-dxf.ts --out <file> [--mb <megabytes> | --entities <n>] [--seed <n>]

import { writeFileSync } from "node:fs";

export interface DxfOptions {
  /** Stop once the file reaches this many bytes (the entity section is cut at an entity boundary). */
  readonly bytes?: number;
  /** Or stop after exactly this many model-space entities. */
  readonly entities?: number;
  readonly seed?: number;
}

export interface Dxf {
  readonly text: string;
  readonly bytes: number;
  /** Model-space entities (block references count once). */
  readonly entities: number;
  /** Model-space extents: the drawing fills `[0, side] x [0, side]`. */
  readonly side: number;
}

/** mulberry32: a tiny seeded generator, enough for repeatable geometry. */
function rng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const LAYERS = [
  ["0", 7],
  ["A-WALL", 1],
  ["A-DOOR", 2],
  ["A-FURN", 3],
  ["A-ANNO-TEXT", 4],
  ["S-GRID", 5],
  ["C-TOPO", 6],
  ["M-PIPE", 8],
] as const;

const BLOCKS = ["CHAIR", "DESK", "VALVE"] as const;

/** Fixed-point numbers as desktop CAD writes them (no exponent, trimmed). */
function n(v: number): string {
  return Number.isFinite(v) ? Number(v.toFixed(4)).toString() : "0";
}

class Writer {
  readonly parts: string[] = [];
  bytes = 0;
  pair(code: number, value: string): void {
    const s = `${code}\n${value}\n`;
    this.parts.push(s);
    this.bytes += s.length;
  }
  pairs(list: ReadonlyArray<readonly [number, string]>): void {
    for (const [c, v] of list) this.pair(c, v);
  }
}

function header(w: Writer, side: number): void {
  w.pairs([
    [0, "SECTION"],
    [2, "HEADER"],
    [9, "$ACADVER"],
    [1, "AC1015"],
    [9, "$INSUNITS"],
    [70, "4"],
    [9, "$EXTMIN"],
    [10, "0"],
    [20, "0"],
    [30, "0"],
    [9, "$EXTMAX"],
    [10, n(side)],
    [20, n(side)],
    [30, "0"],
    [0, "ENDSEC"],
    [0, "SECTION"],
    [2, "TABLES"],
    [0, "TABLE"],
    [2, "LAYER"],
    [70, String(LAYERS.length)],
  ]);
  for (const [name, color] of LAYERS) {
    w.pairs([
      [0, "LAYER"],
      [2, name],
      [70, "0"],
      [62, String(color)],
      [6, "CONTINUOUS"],
    ]);
  }
  w.pairs([
    [0, "ENDTAB"],
    [0, "ENDSEC"],
    [0, "SECTION"],
    [2, "BLOCKS"],
  ]);
  for (const [i, name] of BLOCKS.entries()) {
    w.pairs([
      [0, "BLOCK"],
      [8, "0"],
      [2, name],
      [70, "0"],
      [10, "0"],
      [20, "0"],
      [30, "0"],
    ]);
    // A small symbol: a square, its diagonals and a circle (sizes differ per block).
    const s = 0.6 + i * 0.3;
    const corners = [
      [-s, -s],
      [s, -s],
      [s, s],
      [-s, s],
    ] as const;
    for (let k = 0; k < 4; k += 1) {
      const a = corners[k] ?? corners[0];
      const b = corners[(k + 1) % 4] ?? corners[0];
      line(w, "0", a[0], a[1], b[0], b[1]);
    }
    line(w, "0", -s, -s, s, s);
    line(w, "0", -s, s, s, -s);
    w.pairs([
      [0, "CIRCLE"],
      [8, "0"],
      [10, "0"],
      [20, "0"],
      [30, "0"],
      [40, n(s * 0.5)],
    ]);
    w.pairs([[0, "ENDBLK"]]);
  }
  w.pairs([
    [0, "ENDSEC"],
    [0, "SECTION"],
    [2, "ENTITIES"],
  ]);
}

function line(w: Writer, layer: string, x1: number, y1: number, x2: number, y2: number): void {
  w.pairs([
    [0, "LINE"],
    [8, layer],
    [10, n(x1)],
    [20, n(y1)],
    [30, "0"],
    [11, n(x2)],
    [21, n(y2)],
    [31, "0"],
  ]);
}

const FOOTER_BYTES = "0\nENDSEC\n0\nEOF\n".length;

/** A synthetic drawing of about `bytes` bytes or exactly `entities` entities (default: 20 MB). */
export function generateDxf(options: DxfOptions = {}): Dxf {
  const seed = options.seed ?? 20261104;
  const target =
    options.entities === undefined ? (options.bytes ?? 20 * 1024 * 1024) : Number.POSITIVE_INFINITY;
  const count = options.entities ?? Number.POSITIVE_INFINITY;
  // About 115 bytes per entity on average: size the square for the expected count.
  const expected = Number.isFinite(count) ? count : target / 115;
  const side = Math.max(100, Math.sqrt(expected) * 10);
  const r = rng(seed);
  const range = (lo: number, hi: number): number => lo + (hi - lo) * r();
  const w = new Writer();
  header(w, side);
  let made = 0;
  while (made < count && w.bytes + FOOTER_BYTES < target) {
    const x = range(0, side);
    const y = range(0, side);
    const s = range(0.5, 8);
    const pick = made % 20;
    const layer = LAYERS[1 + (made % (LAYERS.length - 1))]?.[0] ?? "0";
    if (pick < 8) {
      line(w, layer, x, y, x + range(-s, s), y + range(-s, s));
    } else if (pick < 11) {
      w.pairs([
        [0, "CIRCLE"],
        [8, layer],
        [10, n(x)],
        [20, n(y)],
        [30, "0"],
        [40, n(s * 0.5)],
      ]);
    } else if (pick < 14) {
      w.pairs([
        [0, "ARC"],
        [8, layer],
        [10, n(x)],
        [20, n(y)],
        [30, "0"],
        [40, n(s * 0.5)],
        [50, n(range(0, 170))],
        [51, n(range(185, 355))],
      ]);
    } else if (pick < 17) {
      const vertices = 4 + Math.floor(r() * 5);
      w.pairs([
        [0, "LWPOLYLINE"],
        [8, layer],
        [90, String(vertices)],
        [70, made % 2 === 0 ? "1" : "0"],
      ]);
      for (let k = 0; k < vertices; k += 1) {
        w.pair(10, n(x + k * s * 0.3));
        w.pair(20, n(y + range(-s, s) * 0.3));
        if (k === 1) w.pair(42, "0.4");
      }
    } else if (pick < 19) {
      w.pairs([
        [0, "TEXT"],
        [8, "A-ANNO-TEXT"],
        [10, n(x)],
        [20, n(y)],
        [30, "0"],
        [40, n(s * 0.2)],
        [1, `ROOM ${made}`],
      ]);
    } else {
      w.pairs([
        [0, "INSERT"],
        [8, layer],
        [2, BLOCKS[made % BLOCKS.length] ?? "CHAIR"],
        [10, n(x)],
        [20, n(y)],
        [30, "0"],
        [50, n(range(0, 360))],
      ]);
    }
    made += 1;
  }
  w.pairs([
    [0, "ENDSEC"],
    [0, "EOF"],
  ]);
  const text = w.parts.join("");
  return { text, bytes: text.length, entities: made, side };
}

function arg(argv: readonly string[], name: string): string | undefined {
  const at = argv.indexOf(name);
  return at >= 0 ? argv[at + 1] : undefined;
}

if (import.meta.main) {
  const argv = process.argv.slice(2);
  const out = arg(argv, "--out");
  if (out === undefined) {
    process.stderr.write(
      "usage: node perf/gen-dxf.ts --out <file> [--mb <n> | --entities <n>] [--seed <n>]\n",
    );
    process.exit(2);
  }
  const mb = arg(argv, "--mb");
  const entities = arg(argv, "--entities");
  const seed = arg(argv, "--seed");
  const dxf = generateDxf({
    ...(mb !== undefined ? { bytes: Number(mb) * 1024 * 1024 } : {}),
    ...(entities !== undefined ? { entities: Number(entities) } : {}),
    ...(seed !== undefined ? { seed: Number(seed) } : {}),
  });
  writeFileSync(out, dxf.text);
  process.stdout.write(`${out}: ${(dxf.bytes / 1048576).toFixed(1)} MB, ${dxf.entities} entities\n`);
}
