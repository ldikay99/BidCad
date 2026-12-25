#!/usr/bin/env node
// What a history takes: compresses the sessions made by `cargo run --example history` in every way that
// docs/architecture/storage-figures.md compares. Sizes do not depend on the load of the machine, times do.
//
//   node scripts/history/figures.mjs DIR... [--slow] [--level 9] [--as EXT] [--out FILE.json]
//
// DIR holds steps.ndjson, results.ndjson and v<step>.dxf. --slow adds zstd level 19 on huge versions;
// --level is that of the marks. --as EXT takes the versions from v<step>.EXT, for a format of our own.
// Nothing is kept besides FILE.json. The differences with zstd use the program `zstd` (--patch-from).
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { parseArgs } from "node:util";
import { constants, gunzipSync, gzipSync, zstdCompressSync } from "node:zlib";
import { objectDiff, objectPatch, steady } from "./difference.mjs";

const { values: opt, positionals: dirs } = parseArgs({
  allowPositionals: true,
  options: { slow: { type: "boolean" }, level: { type: "string", default: "9" }, as: { type: "string", default: "dxf" }, out: { type: "string" } },
});
const slow = opt.slow;
const LEVEL = Number(opt.level);
const DXF = opt.as === "dxf";
const MARK = 200;

const zstd = (level) => (b) =>
  zstdCompressSync(b, {
    params: {
      [constants.ZSTD_c_compressionLevel]: level,
      [constants.ZSTD_c_windowLog]: Math.min(27, Math.max(17, Math.ceil(Math.log2(b.length + 1)))),
    },
  });
// Level 6 is what the browser's CompressionStream uses.
const WAYS = { gzip: (b) => gzipSync(b, { level: 6 }), gzip9: (b) => gzipSync(b, { level: 9 }), zstd3: zstd(3), zstd9: zstd(9), zstd19: zstd(19) };

const timed = (go) => {
  const t = process.hrtime.bigint();
  const value = go();
  return [value, Number(process.hrtime.bigint() - t) / 1e6];
};
const round = (x, d = 1) => Math.round(x * 10 ** d) / 10 ** d;
const share = (v, q) => v[Math.min(v.length - 1, Math.floor(v.length * q))];

const scratch = mkdtempSync(join(tmpdir(), "history-"));
function patchFrom(baseFile, nextFile, level) {
  const out = join(scratch, "patch");
  const [, ms] = timed(() =>
    execFileSync("zstd", [`-${level}`, `--patch-from=${baseFile}`, "--long=27", nextFile, "-o", out, "-f", "-q"], { stdio: "ignore" }),
  );
  return [statSync(out).size, ms];
}

/** Group codes and values in streams of their own: about what a compact snapshot of our own could win. */
function columns(text) {
  const lines = text.split("\n");
  const codes = [];
  const byCode = new Map();
  for (let i = 0; i + 1 < lines.length; i += 2) {
    codes.push(lines[i].trim());
    const list = byCode.get(lines[i]);
    if (list) list.push(lines[i + 1]);
    else byCode.set(lines[i], [lines[i + 1]]);
  }
  return Buffer.from([codes.join("\n"), ...[...byCode.values()].map((v) => v.join("\n"))].join("\0"));
}

/** What steps take one by one, in blocks of a size, and in the blocks of ADR-0009 (200 steps or 4 MiB). */
function stepSizes(lines) {
  const lengths = lines.map((l) => Buffer.byteLength(l)).sort((x, y) => x - y);
  const out = {
    count: lines.length,
    mean: round(lengths.reduce((x, y) => x + y, 0) / lengths.length, 0),
    median: share(lengths, 0.5),
    p95: share(lengths, 0.95),
    max: lengths.at(-1),
    over256k: lengths.filter((n) => n > 262_144).length,
    blocks: {},
  };
  const rule = [[]];
  let bytes = 0;
  for (const l of lines) {
    // A step above 256 KiB is a version and has no body.
    if (l.length > 262_144) continue;
    if (rule.at(-1).length === 200 || bytes + l.length > 4 << 20) {
      rule.push([]);
      bytes = 0;
    }
    rule.at(-1).push(l);
    bytes += l.length;
  }
  const cut = { rule };
  for (const size of [1, 10, 50, 200, 1000]) {
    cut[size] = [];
    for (let i = 0; i < lines.length; i += size) cut[size].push(lines.slice(i, i + size));
  }
  for (const [name, blocks] of Object.entries(cut)) {
    // Level 19 step by step takes minutes and wins nothing.
    const ways = Object.entries(WAYS).filter(([k]) => k !== "zstd19" || blocks.length < 1000);
    const packed = ways.map(([k, go]) => [k, round(blocks.reduce((n, b) => n + go(Buffer.from(b.join("\n"))).length, 0) / lines.length)]);
    out.blocks[name] = Object.fromEntries(packed);
  }
  out.ruleBlocks = rule.length;
  out.ruleLargest = Math.max(...rule.map((b) => b.reduce((n, l) => n + l.length, 0)));
  return out;
}

function measure(dir) {
  const about = JSON.parse(readFileSync(join(dir, "session.json"), "utf8"));
  const steps = stepSizes(readFileSync(join(dir, "steps.ndjson"), "utf8").trimEnd().split("\n"));
  const results = stepSizes(readFileSync(join(dir, "results.ndjson"), "utf8").trimEnd().split("\n"));

  const at = readdirSync(dir)
    .map((f) => /^v(\d+)\.(.+)$/.exec(f))
    .filter((m) => m?.[2] === opt.as)
    .map((m) => Number(m[1]))
    .sort((x, y) => x - y);
  const file = (n) => join(dir, `v${n}.${opt.as}`);
  // The same version with numbers that do not move (see difference.mjs).
  const still = (n) => {
    if (!DXF) return file(n);
    const to = join(scratch, `${basename(dir)}-${n}`);
    if (!existsSync(to)) writeFileSync(to, steady(readFileSync(file(n), "utf8")));
    return to;
  };
  const last = at.at(-1);
  const whole = {};
  const text = readFileSync(file(last));
  const big = text.length > 8e6;
  const forms = DXF ? { text, binary: readFileSync(join(dir, `v${last}.bin`)), columns: columns(text.toString("utf8")) } : { [opt.as]: text };
  for (const [form, bytes] of Object.entries(forms)) {
    whole[form] = { raw: bytes.length };
    for (const [k, go] of Object.entries(WAYS)) {
      if ((k === "zstd19" || k === "gzip9") && big && !slow) continue;
      const [b, ms] = timed(() => go(bytes));
      whole[form][k] = b.length;
      whole[form][`${k}Ms`] = round(ms, 0);
    }
  }

  // Differences: from a base further and further away.
  const differences = [];
  for (const n of at) {
    if (n === last || differences.length >= 8) continue;
    const apart = last - n;
    if (![50, 200, 400, 1000, 2000, 4000, 10_000, last].includes(apart)) continue;
    const row = { steps: apart, base: n };
    for (const level of [3, 9, 19]) {
      if (level === 19 && big && !slow) continue;
      const [size, ms] = patchFrom(still(n), still(last), level);
      Object.assign(row, { [`zstd${level}`]: size, [`zstd${level}Ms`]: round(ms, 0) });
    }
    if (DXF) {
      row.moving = patchFrom(file(n), file(last), 9)[0];
      const [base, next] = [readFileSync(still(n), "utf8"), readFileSync(still(last), "utf8")];
      const [diff, ms] = timed(() => objectDiff(base, next));
      if (objectPatch(base, diff) !== next) throw new Error(`${dir}: the difference to v${n} does not give the version back`);
      Object.assign(row, { objects: gzipSync(diff, { level: 6 }).length, objectsRaw: diff.length, objectsMs: round(ms, 0) });
    }
    differences.push(row);
  }

  // What the marks (ADR-0009, 3.6) take, for every choice of how often a support and a whole one come. A
  // difference above half of the whole one is stored whole and becomes the new starting point.
  const marks = at.filter((n) => n % MARK === 0);
  const wholes = new Map(marks.map((n) => [n, zstd(LEVEL)(readFileSync(still(n))).length]));
  const known = new Map();
  const between = (a, b) => {
    const key = `${a}-${b}`;
    if (!known.has(key)) known.set(key, patchFrom(still(a), still(b), LEVEL)[0]);
    return known.get(key);
  };
  const schemes = [];
  // One in `support` marks is a support, one in `every` supports is whole.
  for (const support of big ? [2, 5] : [1, 2, 5, 10, 20]) {
    for (const every of big ? [2, 10] : [1, 2, 5, 10, 20]) {
      let [bytes, started, start, lean, leanSize, most, restarts] = [0, 0, null, null, 0, 0, 0];
      marks.forEach((n, i) => {
        const place = i - started;
        const full = wholes.get(n);
        const isSupport = place % support === 0;
        const isWhole = start === null || (isSupport && (place / support) % every === 0);
        const size = isWhole ? full : between(isSupport ? start : lean, n);
        if (isWhole || size > full / 2) {
          if (!isWhole) restarts += 1;
          bytes += full;
          [started, start, lean, leanSize] = [i, n, n, 0];
          most = Math.max(most, 1);
          return;
        }
        bytes += size;
        most = Math.max(most, (wholes.get(start) + (isSupport ? 0 : leanSize) + size) / full);
        if (isSupport) [lean, leanSize] = [n, size];
      });
      schemes.push({ support, every, bytes, aMark: Math.round(bytes / marks.length), most: round(most, 2), restarts });
    }
  }
  const allWhole = [...wholes.values()].reduce((x, y) => x + y, 0);
  rmSync(scratch, { recursive: true, force: true });
  mkdirSync(scratch);
  return { name: basename(dir), about, steps, results, whole, differences, marks: marks.length, allWhole, schemes, digest: createHash("sha256").update(text).digest("hex").slice(0, 12) };
}

try {
  if (gunzipSync(gzipSync("x")).toString() !== "x") throw new Error("gzip");
  const all = dirs.map((d) => {
    const m = measure(d);
    process.stderr.write(`${m.name}: done\n`);
    return m;
  });
  const json = JSON.stringify(all, null, 1);
  if (opt.out) writeFileSync(opt.out, json);
  const table = (rows) => rows.map((r) => `| ${r.join(" | ")} |`).join("\n");
  const kb = (n) => (n === undefined ? "" : n < 1e6 ? `${round(n / 1000)} KB` : `${round(n / 1e6, 2)} MB`);
  for (const m of all) {
    console.log(`\n## ${m.name}: ${m.about.steps} steps, ${m.about.objects} objects\n`);
    console.log(`${m.about.askSnapshot} steps ask for a snapshot today\n`);
    for (const [what, s] of [["commands", m.steps], ["results", m.results]]) {
      console.log(`\n${what}: mean ${s.mean}, median ${s.median}, 95 % under ${s.p95}, largest ${s.max} bytes, ${s.over256k} above 256 KiB; ${s.ruleBlocks} blocks by the rule, the largest ${kb(s.ruleLargest)}\n`);
      console.log(table([["bytes per step, block of", ...Object.keys(WAYS)], ["---", ...Object.keys(WAYS).map(() => "---:")], ...Object.entries(s.blocks).map(([k, v]) => [k, ...Object.keys(WAYS).map((w) => v[w] ?? "")])]));
    }
    console.log(`\n${table([["last version", "raw", ...Object.keys(WAYS)], ["---", "---:", ...Object.keys(WAYS).map(() => "---:")], ...Object.entries(m.whole).map(([k, v]) => [k, kb(v.raw), ...Object.keys(WAYS).map((w) => (v[w] === undefined ? "" : `${kb(v[w])} (${v[`${w}Ms`]} ms)`))])])}`);
    console.log(`\n${table([["difference over steps", "zstd3", "zstd9", "zstd19", "by object, gzip", "zstd9, numbers that move"], ["---", "---:", "---:", "---:", "---:", "---:"], ...m.differences.map((d) => [d.steps, kb(d.zstd3), kb(d.zstd9), kb(d.zstd19), DXF ? `${kb(d.objects)} (${d.objectsMs} ms)` : "", kb(d.moving)])])}`);
    const best = [...m.schemes].sort((x, y) => x.bytes - y.bytes);
    console.log(`\n${m.marks} marks, all whole: ${kb(m.allWhole)}. One support in so many marks, one whole in so many supports:\n`);
    console.log(table([["support", "whole", "all marks", "a mark", "most to load"], ["---:", "---:", "---:", "---:", "---:"], ...best.map((c) => [c.support, c.every, kb(c.bytes), kb(c.aMark), `${c.most} x whole`])]));
  }
} finally {
  rmSync(scratch, { recursive: true, force: true });
}
