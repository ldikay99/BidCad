// The font manifest and the name mapping, without a browser. The manifest is checked against the
// files it describes (apps/web/public/fonts), so the two never drift apart.
import { existsSync, statSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  BUNDLED_FONTS,
  chooseFont,
  type FontEngine,
  FontLoader,
  faceAliases,
  fallbackFont,
  fontFamilies,
  fontNameKey,
  isStrokeFont,
} from "../src/fonts.ts";
import { type EnvEntry, foldEnv, type JournalRecord, vfsKey } from "../src/journal.ts";
import { memoryUserFonts, UserFontLibrary } from "../src/userFonts.ts";

const FONTS_DIR = new URL("../../../apps/web/public/fonts/", import.meta.url);

const need = (name: string, bold = false, italic = false) => ({ name, bold, italic });

describe("bundled font manifest", () => {
  it("lists every file with its size, and nothing else is bundled", () => {
    const files = BUNDLED_FONTS.families.flatMap((f) =>
      [f.regular, f.bold, f.italic, f.boldItalic].filter((x) => x !== undefined),
    );
    for (const face of files) {
      const path = new URL(face.file, FONTS_DIR);
      expect(existsSync(path), face.file).toBe(true);
      expect(statSync(path).size, face.file).toBe(face.size);
    }
    expect(new Set(files.map((f) => f.file)).size).toBe(files.length);
  });

  it("keeps every registration within the engine's alias limit", () => {
    for (const f of BUNDLED_FONTS.families) {
      for (const kind of ["regular", "bold", "italic", "boldItalic"] as const) {
        const aliases = faceAliases(f, kind);
        expect(aliases.length).toBeLessThanOrEqual(64);
        expect(new Set(aliases).size).toBe(aliases.length);
        for (const a of aliases) expect(a.length).toBeLessThanOrEqual(256);
      }
    }
  });

  it("registers a small Latin set at startup, and the CJK files only on demand", () => {
    const startup = BUNDLED_FONTS.families.filter((f) => f.startup).map((f) => f.regular.file);
    expect(startup).toEqual([
      "LiberationSans-Regular.ttf",
      "LiberationSerif-Regular.ttf",
      "LiberationMono-Regular.ttf",
    ]);
    const bytes = BUNDLED_FONTS.families.filter((f) => f.startup).reduce((n, f) => n + f.regular.size, 0);
    expect(bytes).toBeLessThan(1_500_000);
  });
});

describe("drawing font names", () => {
  it("map the classic families to metric-compatible Liberation faces", () => {
    expect(chooseFont(need("arial.ttf"))?.file).toBe("LiberationSans-Regular.ttf");
    expect(chooseFont(need("Arial"))?.file).toBe("LiberationSans-Regular.ttf");
    expect(chooseFont(need("Helvetica"))?.file).toBe("LiberationSans-Regular.ttf");
    expect(chooseFont(need("ARIALBD.TTF"))?.file).toBe("LiberationSans-Bold.ttf");
    expect(chooseFont(need("Arial", true))?.file).toBe("LiberationSans-Bold.ttf");
    expect(chooseFont(need("Arial", true, true))?.file).toBe("LiberationSans-BoldItalic.ttf");
    expect(chooseFont(need("Arial Bold"))?.file).toBe("LiberationSans-Bold.ttf");
    expect(chooseFont(need("times.ttf"))?.file).toBe("LiberationSerif-Regular.ttf");
    expect(chooseFont(need("Times New Roman", false, true))?.file).toBe("LiberationSerif-Italic.ttf");
    expect(chooseFont(need("timesbd.ttf"))?.file).toBe("LiberationSerif-Bold.ttf");
    expect(chooseFont(need("cour.ttf"))?.file).toBe("LiberationMono-Regular.ttf");
    expect(chooseFont(need("Courier New", true))?.file).toBe("LiberationMono-Bold.ttf");
    expect(chooseFont(need("arialn.ttf"))?.file).toBe("NotoSans-Condensed.ttf");
    expect(chooseFont(need("SimSun"))?.file).toBe("NotoSansSC-Regular.otf");
    // A family without the asked-for face gets its regular one.
    expect(chooseFont(need("Verdana", true))?.file).toBe("NotoSans-Regular.ttf");
    expect(chooseFont(need("no such family"))).toBeNull();
  });

  it("leave single-stroke drafting fonts to the built-in stroke font", () => {
    for (const n of [
      "txt.shx",
      "simplex",
      "ROMANS.SHX",
      "isocp",
      "isocpeur.ttf",
      "anything.shx",
      "",
      "BidCad Stroke",
    ]) {
      expect(isStrokeFont(n), n).toBe(true);
      expect(chooseFont(need(n)), n).toBeNull();
    }
    expect(isStrokeFont("arial.ttf")).toBe(false);
  });

  it("register each face under the names the text layout looks up", () => {
    const sans = BUNDLED_FONTS.families[0];
    if (!sans) throw new Error("no families");
    expect(faceAliases(sans, "regular")).toContain("arial");
    expect(faceAliases(sans, "bold")).toEqual(
      expect.arrayContaining(["arialbd", "arial bold", "arial-bold", "helvetica bold"]),
    );
    expect(faceAliases(sans, "italic")).toEqual(expect.arrayContaining(["ariali", "arial italic"]));
    expect(faceAliases(sans, "boldItalic")).toEqual(
      expect.arrayContaining(["arialbi", "arial bold italic", "arial-bolditalic"]),
    );
    expect(fontNameKey("  Arial.TTF ")).toBe("arial");
  });

  it("find a fallback face per script", () => {
    expect(fallbackFont("arabic")?.file).toBe("NotoSansArabic-Regular.ttf");
    expect(fallbackFont("hebrew")?.file).toBe("NotoSansHebrew-Regular.ttf");
    expect(fallbackFont("han")?.file).toBe("NotoSansSC-Regular.otf");
    expect(fallbackFont("kana")?.file).toBe("NotoSansJP-Regular.otf");
    expect(fallbackFont("hangul")?.file).toBe("NotoSansKR-Regular.otf");
    expect(fallbackFont("greek")?.file).toBe("LiberationSans-Regular.ttf");
  });

  it("offer the bundled families and other registered fonts to the Text Style dialog", () => {
    const list = fontFamilies(["arial", "liberationsans-regular", "my local font"]);
    expect(list.slice(0, 3)).toEqual(["Liberation Sans", "Liberation Serif", "Liberation Mono"]);
    expect(list).toContain("Noto Sans Arabic");
    expect(list.at(-1)).toBe("my local font");
    expect(list).not.toContain("arial");
  });
});

describe("journal environment", () => {
  const rec = (seq: number, entry: EnvEntry): JournalRecord<EnvEntry> => ({ seq, entry });
  const b = new ArrayBuffer(1);

  it("normalises paths as the engine does", () => {
    expect(vfsKey("/Plans\\Site.DXF")).toBe("plans/site.dxf");
    expect(vfsKey("a/./b/../c")).toBe("a/c");
    expect(vfsKey("..")).toBeNull();
    expect(vfsKey("")).toBe("");
  });

  it("keeps only what still matters, in order", () => {
    const env = foldEnv(
      [],
      [
        rec(1, { kind: "vfsPut", path: "a/x.dxf", bytes: b }),
        rec(2, { kind: "vfsPut", path: "b/y.lsp", bytes: b }),
        rec(3, { kind: "font", name: "A.ttf", aliases: [] }),
        rec(4, { kind: "vfsPut", path: "/A/X.DXF", bytes: b }),
        rec(5, { kind: "vfsMkdir", path: "lib" }),
        rec(6, { kind: "vfsRemove", path: "b" }),
        rec(7, { kind: "font", name: "a", aliases: ["x"] }),
        rec(8, { kind: "vfsPut", path: "../bad", bytes: b }),
      ],
    );
    expect(env.map((r) => r.seq)).toEqual([4, 5, 7, 8]);
    expect(foldEnv(env, [rec(9, { kind: "vfsRemove", path: "/" })]).map((r) => r.seq)).toEqual([7, 8]);
  });
});

describe("font loader", () => {
  it("registers the startup set, then what the drawings need, once", async () => {
    let needs = {
      families: [need("timesbd.ttf"), need("gost type a")],
      scripts: ["arabic" as const],
      truncated: false,
    };
    const registered: Array<{ name: string; aliases: readonly string[]; url?: string }> = [];
    const fetched: string[] = [];
    const deltas = new Set<(d: never) => void>();
    const engine: FontEngine = {
      ready: Promise.resolve({ protocolVersion: 2, engineVersion: "x", testHooks: false }),
      onDelta: (l) => {
        deltas.add(l as never);
        return () => deltas.delete(l as never);
      },
      onRecovered: () => () => undefined,
      fontList: async () => ({
        value: { stroke: "BidCad Stroke", registered: ["liberationmono-regular"], system: [] },
      }),
      fontNeeds: async () => ({ value: needs }),
      registerFont: async (name, _bytes, o) => {
        registered.push({ name, aliases: o?.aliases ?? [], ...(o?.url ? { url: o.url } : {}) });
        return undefined;
      },
    };
    const loader = new FontLoader(engine, {
      baseUrl: "https://example.test/app/fonts/",
      fetch: async (url) => {
        fetched.push(url);
        return new Response(new Uint8Array([0, 1, 0, 0]));
      },
      debounceMs: 1,
    });
    loader.start();
    await loader.idle();
    expect(registered.map((r) => r.name)).toEqual([
      "LiberationSans-Regular.ttf",
      "LiberationSerif-Regular.ttf",
      "LiberationSerif-Bold.ttf",
      "NotoSansArabic-Regular.ttf",
    ]);
    expect(registered[0]?.url).toBe("https://example.test/app/fonts/LiberationSans-Regular.ttf");
    expect(registered[2]?.aliases).toContain("timesbd");
    expect(fetched).toHaveLength(4);
    // Asked again with nothing new: nothing is fetched twice.
    needs = { families: [need("timesbd.ttf")], scripts: [], truncated: false };
    await loader.check();
    expect(fetched).toHaveLength(4);
    loader.stop();
  });

  it("registers the person's library fonts after the startup set, and skips installed fonts without the API", async () => {
    const registered: string[] = [];
    const engine: FontEngine = {
      ready: Promise.resolve({ protocolVersion: 2, engineVersion: "x", testHooks: false }),
      onDelta: () => () => undefined,
      onRecovered: () => () => undefined,
      fontList: async () => ({ value: { stroke: "BidCad Stroke", registered: [], system: [] } }),
      fontNeeds: async () => ({ value: { families: [need("Futura")], scripts: [], truncated: false } }),
      registerFont: async (name) => {
        registered.push(name);
        return undefined;
      },
    };
    const library = new UserFontLibrary(memoryUserFonts());
    const shape = new Uint8Array(64);
    shape.set([0x41, 0x75, 0x74, 0x6f, 0x43, 0x41, 0x44, 0x2d, 0x38, 0x36, 0x20]);
    await library.add(
      { registerFont: async () => undefined },
      { name: "romans.shx", arrayBuffer: async () => shape.buffer },
    );
    const loader = new FontLoader(engine, {
      baseUrl: "https://example.test/fonts/",
      fetch: async () => new Response(new Uint8Array([0, 1, 0, 0])),
      debounceMs: 1,
      userFonts: library,
    });
    loader.start();
    await loader.idle();
    expect(registered).toEqual([
      "LiberationSans-Regular.ttf",
      "LiberationSerif-Regular.ttf",
      "LiberationMono-Regular.ttf",
      "romans.shx",
    ]);
    loader.stop();
  });
});
