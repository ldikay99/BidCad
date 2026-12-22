import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { inflateSync } from "node:zlib";
import { afterEach, describe, expect, it } from "vitest";
import { packFiles } from "../src/files3d.ts";
import { encodePng } from "../src/png.ts";
import { crc32, zipFiles } from "../src/zip.ts";

const text = (s: string) => new TextEncoder().encode(s);
const dirs: string[] = [];
afterEach(() => {
  for (const d of dirs.splice(0)) rmSync(d, { recursive: true, force: true });
});

describe("zipFiles", () => {
  it("writes an archive other programs read", () => {
    const dir = mkdtempSync(join(tmpdir(), "bidcad-zip-"));
    dirs.push(dir);
    const image = Uint8Array.from({ length: 3000 }, (_, i) => (i * 7) & 255);
    const zip = zipFiles([
      { name: "Casa/modelo año.obj", bytes: text("v 0 0 0\n") },
      { name: "../../etc/evil.txt", bytes: text("inside") },
      { name: "a.png", bytes: image },
      { name: "A.png", bytes: text("second") },
      { name: "empty", bytes: new Uint8Array(0) },
    ]);
    writeFileSync(join(dir, "x.zip"), zip);
    // Python's reader checks the CRCs and both copies of the headers.
    const script = `import sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
assert z.testzip() is None
print("|".join(z.namelist()))
z.extractall(sys.argv[2])`;
    const names = execFileSync("python3", ["-I", "-c", script, join(dir, "x.zip"), dir], {
      encoding: "utf8",
    });
    expect(names.trim()).toBe("Casa/modelo año.obj|etc/evil.txt|a.png|A (2).png|empty");
    expect(readFileSync(join(dir, "a.png")).equals(Buffer.from(image))).toBe(true);
    expect(readFileSync(join(dir, "Casa/modelo año.obj"), "utf8")).toBe("v 0 0 0\n");
  });

  it("knows the CRC of the standard's example", () => {
    expect(crc32(text("1234"), text("56789"))).toBe(0xcbf43926);
  });

  it("packs only when there is more than one file", () => {
    const glb = { name: "House.glb", mime: "model/gltf-binary", bytes: text("glTF") };
    expect(packFiles([glb], "House")).toBe(glb);
    const both = packFiles(
      [glb, { name: "House.py", mime: "text/x-python", bytes: text("#") }],
      "House.blend",
    );
    expect(both).toMatchObject({ name: "House.zip", mime: "application/zip" });
  });
});

describe("encodePng", () => {
  it("keeps every pixel", async () => {
    const [w, h] = [5, 130];
    const rgba = Uint8ClampedArray.from({ length: w * h * 4 }, (_, i) =>
      i % 4 === 3 ? 255 : (i * 37) & 255,
    );
    const png = Buffer.from(await (await encodePng(rgba, w, h)).arrayBuffer());
    expect(png.subarray(1, 4).toString()).toBe("PNG");
    expect([png.readUInt32BE(16), png.readUInt32BE(20)]).toEqual([w, h]);
    const at = png.indexOf("IDAT");
    const raw = inflateSync(png.subarray(at + 4, at + 4 + png.readUInt32BE(at - 4)));
    const row = w * 3 + 1;
    expect(raw.length).toBe(row * h);
    const seen = new Uint8Array(w * h * 3);
    for (let y = 0; y < h; y++) {
      expect(raw[y * row]).toBe(2);
      for (let x = 0; x < w * 3; x++) {
        const above = y === 0 ? 0 : (seen[(y - 1) * w * 3 + x] ?? 0);
        seen[y * w * 3 + x] = (raw[y * row + 1 + x] ?? 0) + above;
      }
    }
    expect([...seen]).toEqual([...rgba].filter((_, i) => i % 4 !== 3));
  });
});
