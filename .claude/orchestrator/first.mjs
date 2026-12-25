// Is the first settled 3D picture of a fresh browser on the real card whole? node first.mjs URL ROUNDS gl|vulkan
import { createRequire } from "node:module"; import { createHash } from "node:crypto"; import fs from "node:fs";
const { chromium } = createRequire("/media/dikay/Disco F/BidCad/.claude/worktrees/join/packages/engine-client/package.json")("playwright");
const [url, n, how] = process.argv.slice(2);
const args = ["--headless=new", "--enable-gpu", "--ignore-gpu-blocklist", ...(how === "gl" ? ["--use-gl=angle", "--use-angle=gl-egl", "--disable-features=WebGPU"] : ["--use-angle=vulkan", "--enable-features=Vulkan", "--enable-unsafe-webgpu"])];
const seen = new Map(), out = process.env.HOME + "/.cache/bidcad/work/orchestrator/first"; fs.mkdirSync(out, { recursive: true });
setTimeout(() => { console.log("TOO LONG"); process.exit(2); }, 240_000).unref();
for (let r = 0; r < Number(n); r++) {
  const b = await chromium.launch({ executablePath: "/usr/bin/google-chrome", args });
  try {
    const page = await b.newPage({ viewport: { width: 1280, height: 720 } });
    await page.goto(url);
    await page.waitForFunction(() => document.querySelector('[data-testid="canvas-host"]')?.dataset.engine === "ready", null, { timeout: 60_000 });
    if (r === 0) console.log(await page.evaluate(() => { const g = new OffscreenCanvas(1, 1).getContext("webgl2"); const e = g?.getExtension("WEBGL_debug_renderer_info"); return `${e ? g.getParameter(e.UNMASKED_RENDERER_WEBGL) : "no webgl2"} | webgpu ${"gpu" in navigator}`; }));
    const line = page.locator("[data-bc-command-line]");
    for (const c of ["insunits 6", "box 0,0 1,0.6 0.9", "zoom e"]) { await line.fill(c); await line.press("Enter"); await page.waitForTimeout(150); }
    await page.getByRole("group", { name: "View mode" }).first().getByRole("button", { name: "3D view" }).click();
    let last = "", same = 0, frames = 0;
    const t = Date.now();
    while (same < 6 && Date.now() - t < 15_000) {
      const png = await page.screenshot({ clip: { x: 420, y: 260, width: 440, height: 300 } }); const h = createHash("md5").update(png).digest("hex").slice(0, 8);
      if (h === last && (await page.getByTestId("loading").count()) === 0) same++; else { same = 0; frames++; last = h; }
      if (!seen.has(h) || same === 6) fs.writeFileSync(`${out}/${how}-${h}.png`, png);
      await page.waitForTimeout(60);
    }
    seen.set(last, (seen.get(last) ?? 0) + 1); console.log(`${r} settled ${last} after ${Date.now() - t} ms, ${frames} different pictures`);
  } finally { await b.close(); }
}
console.log([...seen].map(([h, c]) => `${h} x${c}`).join("  "));
