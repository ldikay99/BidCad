// The person's font library and the installed-font mapping, without a browser (a memory store and a
// fake engine stand in for IndexedDB and the worker).
import { describe, expect, it } from "vitest";
import type { LocalFont } from "../src/fonts.ts";
import { mapLocalFonts, matchLocalFont } from "../src/localFonts.ts";
import {
  detectFontKind,
  isFontFileName,
  MAX_USER_FONT_BYTES,
  MAX_USER_FONTS,
  memoryUserFonts,
  splitFontFiles,
  UserFontError,
  UserFontLibrary,
} from "../src/userFonts.ts";

const SHAPE_SIGNATURE = [0x41, 0x75, 0x74, 0x6f, 0x43, 0x41, 0x44, 0x2d, 0x38, 0x36, 0x20];

function bytes(head: number[], size = 64): ArrayBuffer {
  const b = new Uint8Array(size);
  b.set(head);
  return b.buffer;
}
const shx = () => bytes([...SHAPE_SIGNATURE, ...new TextEncoder().encode("shapes 1.0\r\n\x1a")]);
const ttf = () => bytes([0, 1, 0, 0]);
const file = (name: string, data: ArrayBuffer) => ({ name, arrayBuffer: async () => data });

class FakeEngine {
  registered: Array<{ name: string; size: number; aliases: readonly string[] }> = [];
  executed: Array<{ id: string; params: { name: string } }> = [];
  refuse = false;
  async registerFont(name: string, data: ArrayBuffer, options?: { aliases?: readonly string[] }) {
    if (this.refuse) throw new Error("not a TrueType, OpenType or compiled shape font");
    this.registered.push({ name, size: data.byteLength, aliases: options?.aliases ?? [] });
    return {};
  }
  async execute(id: string, params: { name: string }) {
    this.executed.push({ id, params });
    return {};
  }
}

describe("font files", () => {
  it("are recognised by their first bytes", () => {
    expect(detectFontKind(shx())).toBe("shape");
    expect(detectFontKind(ttf())).toBe("truetype");
    expect(detectFontKind(bytes([0x4f, 0x54, 0x54, 0x4f]))).toBe("opentype");
    expect(detectFontKind(bytes([0x74, 0x74, 0x63, 0x66]))).toBe("collection");
    expect(detectFontKind(bytes([0x74, 0x72, 0x75, 0x65]))).toBe("truetype");
    expect(detectFontKind(bytes([0x50, 0x4b, 3, 4]))).toBeNull();
    expect(detectFontKind(new Uint8Array(3))).toBeNull();
  });

  it("are told apart from drawings by name", () => {
    expect(isFontFileName("ROMANS.SHX") && isFontFileName("a.ttf") && isFontFileName(" b.otf ")).toBe(true);
    expect(isFontFileName("plan.dxf") || isFontFileName("shx")).toBe(false);
    const { fonts, others } = splitFontFiles([
      { name: "plan.dxf" },
      { name: "romans.shx" },
      { name: "x.ttc" },
    ]);
    expect(fonts.map((f) => f.name)).toEqual(["romans.shx", "x.ttc"]);
    expect(others.map((f) => f.name)).toEqual(["plan.dxf"]);
  });
});

describe("the font library", () => {
  it("registers a font with the engine, keeps it, and registers it again on a new engine", async () => {
    const lib = new UserFontLibrary(memoryUserFonts());
    const engine = new FakeEngine();
    let changes = 0;
    lib.subscribe(() => {
      changes += 1;
    });
    const added = await lib.add(engine, file("C:\\fonts\\Romans.shx", shx()));
    expect(added).toMatchObject({ name: "Romans.shx", kind: "shape", size: 64 });
    expect(engine.registered.map((r) => r.name)).toEqual(["Romans.shx"]);
    await lib.add(engine, file("arial.ttf", ttf()));
    expect((await lib.list()).map((f) => f.name)).toEqual(["arial.ttf", "Romans.shx"]);
    expect(changes).toBe(2);
    const fresh = new FakeEngine();
    expect(await lib.registerAll(fresh)).toBe(2);
    expect(fresh.registered.map((r) => r.name).sort()).toEqual(["Romans.shx", "arial.ttf"]);
  });

  it("replaces a font added again under the same name (any case)", async () => {
    const lib = new UserFontLibrary(memoryUserFonts());
    const engine = new FakeEngine();
    await lib.add(engine, file("romans.shx", shx()));
    await lib.add(engine, file("ROMANS.SHX", shx()));
    expect((await lib.list()).map((f) => f.name)).toEqual(["ROMANS.SHX"]);
  });

  it("refuses files that are not fonts, too large or refused by the engine, keeping nothing", async () => {
    const lib = new UserFontLibrary(memoryUserFonts());
    const engine = new FakeEngine();
    const refusal = async (p: Promise<unknown>) => {
      try {
        await p;
      } catch (e) {
        return e instanceof UserFontError ? e.reason : "other";
      }
      return "accepted";
    };
    expect(await refusal(lib.add(engine, file("plan.shx", bytes([1, 2, 3, 4]))))).toBe("notAFont");
    expect(
      await refusal(lib.add(engine, file("big.ttf", bytes([0, 1, 0, 0], MAX_USER_FONT_BYTES + 1)))),
    ).toBe("tooLarge");
    engine.refuse = true;
    expect(await refusal(lib.add(engine, file("bad.shx", shx())))).toBe("engine");
    expect(await lib.list()).toEqual([]);
    engine.refuse = false;
    for (let i = 0; i < MAX_USER_FONTS; i += 1) await lib.add(engine, file(`f${i}.ttf`, ttf()));
    expect(await refusal(lib.add(engine, file("one-more.ttf", ttf())))).toBe("tooMany");
  });

  it("removes a font from the library and from the engine", async () => {
    const lib = new UserFontLibrary(memoryUserFonts());
    const engine = new FakeEngine();
    await lib.add(engine, file("romans.shx", shx()));
    await lib.remove(engine, "romans.shx");
    expect(await lib.list()).toEqual([]);
    expect(engine.executed).toEqual([{ id: "fonts.remove", params: { name: "romans.shx" } }]);
  });

  it("survives a store that fails", async () => {
    const broken = {
      list: async () => {
        throw new Error("blocked");
      },
      get: async () => null,
      put: async () => {
        throw new Error("quota");
      },
      remove: async () => undefined,
    };
    const lib = new UserFontLibrary(broken);
    const engine = new FakeEngine();
    expect(await lib.list()).toEqual([]);
    await expect(lib.add(engine, file("romans.shx", shx()))).rejects.toMatchObject({ reason: "storage" });
    // Registered for this session even though it could not be kept.
    expect(engine.registered.length).toBe(1);
    expect(await lib.registerAll(engine)).toBe(0);
  });
});

describe("installed fonts", () => {
  const font = (family: string, style: string, fullName: string, postscriptName: string): LocalFont => ({
    family,
    style,
    fullName,
    postscriptName,
    blob: async () => new Blob([new Uint8Array([0, 1, 0, 0])]),
  });
  const installed = [
    font("Gill Sans", "Bold", "Gill Sans Bold", "GillSans-Bold"),
    font("Gill Sans", "Regular", "Gill Sans", "GillSans"),
    font("Futura", "Medium", "Futura Medium", "Futura-Medium"),
  ];

  it("match drawing font names by full, PostScript or family name", () => {
    expect(matchLocalFont("gillsans.ttf", installed)?.style).toBe("Regular");
    expect(matchLocalFont("GillSans-Bold", installed)?.style).toBe("Bold");
    expect(matchLocalFont("Futura", installed)?.fullName).toBe("Futura Medium");
    expect(matchLocalFont("Optima", installed)).toBeNull();
    expect(matchLocalFont("", installed)).toBeNull();
  });

  it("are registered under the drawing's name; shape font names are skipped", async () => {
    const engine = new FakeEngine();
    const mapped = await mapLocalFonts(engine, ["gillsans.ttf", "romans.shx", "Optima"], installed);
    expect([...mapped]).toEqual([["gillsans.ttf", "Gill Sans"]]);
    expect(engine.registered).toEqual([
      { name: "Gill Sans", size: 4, aliases: ["gillsans.ttf", "GillSans", "Gill Sans"] },
    ]);
  });
});
