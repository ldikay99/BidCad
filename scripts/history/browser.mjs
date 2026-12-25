#!/usr/bin/env node
// Opening a drawing with its history in a browser, and what saving costs there
// (docs/architecture/storage-figures.md): from "nothing" (the engine is loaded, no drawing) to "drawn", for a
// version alone and for a version with the steps after it, all as compressed bytes; then a snapshot, its
// compression with what browsers have built in, and the difference to an older version.
//
//   node scripts/history/browser.mjs WASM_DIR DIR:FROM:TO... [--packer DIR] [--level 9] [--runs N] [--out FILE.json]
//
// WASM_DIR holds bidcad_wasm.js (`cargo xtask wasm` writes packages/engine-client/wasm). DIR is a session made
// by `cargo run --example history`. --packer adds the packing of differences: DIR holds packer.js, the module of
// scripts/history/packer (see there). Uses the graphics card like a person's browser; needs `pnpm install`.
import { createReadStream, existsSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { loadavg } from "node:os";
import { basename, join, resolve } from "node:path";
import { gzipSync } from "node:zlib";
import { objectDiff, pieces } from "./difference.mjs";

const args = process.argv.slice(2);
const option = (name) => {
  const i = args.indexOf(name);
  return i < 0 ? undefined : args.splice(i, 2)[1];
};
const runs = Number(option("--runs") ?? 3);
const outFile = option("--out");
const packer = option("--packer");
const level = Number(option("--level") ?? 9);
const [wasm, ...cases] = args;
const { chromium } = createRequire(resolve("packages/engine-client/package.json"))("playwright");

const WORKER = `
import init, { Engine } from "/wasm/bidcad_wasm.js";
const inflate = async (b) => new Uint8Array(await new Response(new Blob([b]).stream().pipeThrough(new DecompressionStream("gzip"))).arrayBuffer());
const gzip = async (b) => new Uint8Array(await new Response(new Blob([b]).stream().pipeThrough(new CompressionStream("gzip"))).arrayBuffer());
${pieces}
${objectDiff}
let engine, id = 0;
const ask = (method, params, bytes) => {
  const r = engine.request({ id: ++id, method, params }, bytes);
  if (r.err) throw new Error(method + ": " + JSON.stringify(r.err));
  return r;
};
const frame = () => new Promise((go) => requestAnimationFrame(go));
onmessage = async (e) => {
  try {
    const { canvas, base, steps, packer, level } = e.data;
    const module = await init({ module_or_path: "/wasm/bidcad_wasm_bg.wasm" });
    engine = new Engine();
    engine.configureGpu(true, true);
    ask("input.resize", { width: canvas.width, height: canvas.height, dpr: 1 });
    engine.attachCanvas(canvas);
    for (let i = 0; i < 600 && !engine.gpuReady(); i++) { engine.renderFrame(performance.now()); await frame(); }
    while (engine.wantsFrame()) { engine.renderFrame(performance.now()); await frame(); }
    const out = { gpu: engine.frameStats().adapter, heap0: engine.frameStats().heapBytes };
    const t0 = performance.now();
    const lap = (name, from) => { out[name] = performance.now() - from; return performance.now(); };
    const bytes = await inflate(await (await fetch(base)).arrayBuffer());
    let t = lap("fetchInflateMs", t0);
    ask("doc.open", { name: "drawing.dxf", restore: false }, bytes);
    ask("doc.close", { index: 0 });
    t = lap("readMs", t);
    if (steps) {
      const lines = new TextDecoder().decode(await inflate(await (await fetch(steps)).arrayBuffer())).split("\\n");
      out.steps = lines.length;
      out.failed = 0;
      for (const l of lines) try { ask("journal.replay", { record: JSON.parse(l) }); } catch { out.failed += 1; }
      t = lap("replayMs", t);
    }
    let longest = 0;
    do {
      const f = performance.now();
      engine.renderFrame(f);
      longest = Math.max(longest, performance.now() - f);
      await frame();
    } while (engine.wantsFrame());
    lap("drawMs", t);
    out.longestFrameMs = longest;
    out.totalMs = performance.now() - t0;
    out.prims = engine.frameStats().prims;
    out.heap = engine.frameStats().heapBytes;
    t = performance.now();
    const snap = new Uint8Array(ask("doc.snapshot").bytes);
    t = lap("snapshotMs", t);
    out.snapshotBytes = snap.length;
    const packed = await gzip(snap);
    t = lap("gzipMs", t);
    out.gzipBytes = packed.length;
    out.heapAfterSave = engine.frameStats().heapBytes;
    const text = new TextDecoder();
    const diff = objectDiff(text.decode(bytes), text.decode(snap));
    out.diffBytes = (await gzip(new TextEncoder().encode(diff))).length;
    t = lap("diffMs", t);
    if (packer) {
      const p = await import("/packer/packer.js");
      const m = await p.default({ module_or_path: "/packer/packer_bg.wasm" });
      t = performance.now();
      const whole = p.pack(new Uint8Array(0), snap, level);
      t = lap("packWholeMs", t);
      const part = p.pack(bytes, snap, level);
      t = lap("packMs", t);
      const back = p.unpack(bytes, part, snap.length);
      lap("unpackMs", t);
      if (back.length !== snap.length || back.some((x, i) => x !== snap[i])) throw new Error("unpacked wrong");
      Object.assign(out, { wholeBytes: whole.length, packBytes: part.length, packHeap: m.memory.buffer.byteLength });
    }
    out.zstdBuiltIn = (() => { try { new CompressionStream("zstd"); return true; } catch { return false; } })();
    postMessage(out);
  } catch (err) { postMessage({ error: String(err?.stack ?? err) }); }
};`;

const files = new Map();
const HTML = `<!doctype html><canvas width=1440 height=900></canvas><script>
window.go = (base, steps, packer, level) => new Promise((done) => {
  const w = new Worker("/worker.js", { type: "module" });
  const canvas = document.querySelector("canvas").transferControlToOffscreen();
  w.onmessage = (e) => { w.terminate(); done(e.data); };
  w.onerror = (e) => done({ error: e.message });
  w.postMessage({ canvas, base, steps, packer, level }, [canvas]);
});</script>`;
const server = createServer((req, res) => {
  const send = (type, body) => res.writeHead(200, { "content-type": type }).end(body);
  if (req.url === "/") return send("text/html", HTML);
  if (req.url === "/worker.js") return send("text/javascript", WORKER);
  if (files.has(req.url)) return send("application/octet-stream", files.get(req.url));
  const [, folder, f] = /^\/(wasm|packer)\/([\w./-]+)$/.exec(req.url ?? "") ?? [];
  const path = f && !f.includes("..") && join(folder === "wasm" ? wasm : (packer ?? wasm), f);
  if (path && existsSync(path)) {
    res.writeHead(200, { "content-type": f.endsWith(".wasm") ? "application/wasm" : "text/javascript" });
    return createReadStream(path).pipe(res);
  }
  return res.writeHead(404).end();
});
const port = Number(process.env.BIDCAD_PREVIEW_PORT ?? 47317);
await new Promise((ok) => server.listen(port, "127.0.0.1", ok));
const results = [];
const browser = await chromium.launch({ args: ["--use-angle=vulkan", "--enable-features=Vulkan", "--ignore-gpu-blocklist"] });
try {
  for (const c of cases) {
    const [dir, from, to] = c.split(":");
    const lines = readFileSync(join(dir, "steps.ndjson"), "utf8").trimEnd().split("\n").slice(Number(from), Number(to));
    files.clear();
    files.set("/base", gzipSync(readFileSync(join(dir, `v${from}.dxf`))));
    files.set("/steps", gzipSync(lines.join("\n")));
    const all = [];
    for (let i = 0; i < runs; i += 1) {
      const page = await browser.newPage();
      await page.goto(`http://127.0.0.1:${port}/`);
      const load = loadavg()[0];
      const r = await page.evaluate(([s, p, l]) => window.go("/base", s, p, l), [lines.length ? "/steps" : null, Boolean(packer), level]);
      if (r.error) throw new Error(`${c}: ${r.error}`);
      all.push({ ...r, load });
      await page.close();
    }
    all.sort((a, b) => a.totalMs - b.totalMs);
    const row = { session: basename(dir), from: Number(from), to: Number(to), sent: files.get("/base").length + (lines.length ? files.get("/steps").length : 0), ...all[Math.floor(all.length / 2)], fastestMs: all[0].totalMs };
    results.push(row);
    console.log(JSON.stringify(row, (_, v) => (typeof v === "number" ? Math.round(v * 10) / 10 : v)));
  }
  if (outFile) writeFileSync(outFile, JSON.stringify(results, null, 1));
} finally {
  await browser.close();
  server.close();
}
