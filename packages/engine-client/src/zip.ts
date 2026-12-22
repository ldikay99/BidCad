// A small zip writer for downloads of several files: stored, not compressed (images and GLB are already
// compressed, and the text files next to them are small). No streams, no dependency.

export interface ZipEntry {
  /** Path inside the archive, `/` separators. */
  name: string;
  bytes: Uint8Array<ArrayBuffer>;
}

const CRC_TABLE = /* @__PURE__ */ (() =>
  Uint32Array.from({ length: 256 }, (_, n) => {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    return c;
  }))();

/** CRC-32 (zip, PNG) of the chunks one after the other. */
export function crc32(...chunks: readonly Uint8Array[]): number {
  let c = 0xffffffff;
  for (const chunk of chunks) for (const b of chunk) c = (CRC_TABLE[(c ^ b) & 255] ?? 0) ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

/** A name that stays inside the folder the archive is unpacked in. */
function safeName(name: string): string {
  const parts = name.split(/[\\/]+/).filter((p) => p !== "" && p !== "." && p !== "..");
  return parts.map((p) => p.replace(/[:*?"<>|]/g, "_").replace(/\p{Cc}/gu, "_")).join("/") || "file";
}

/** The files as one zip archive. Two files of the same name both stay (`a.png`, `a (2).png`). */
export function zipFiles(entries: readonly ZipEntry[], date = new Date()): Uint8Array<ArrayBuffer> {
  const used = new Set<string>();
  const files = entries.map((e) => {
    const safe = safeName(e.name);
    let name = safe;
    for (let n = 2; used.has(name.toLowerCase()); n++) name = safe.replace(/(\.[^./]*)?$/, ` (${n})$1`);
    used.add(name.toLowerCase());
    return { name: new TextEncoder().encode(name), bytes: e.bytes, crc: crc32(e.bytes), at: 0 };
  });
  const size = files.reduce((n, f) => n + 30 + 46 + 2 * f.name.length + f.bytes.length, 22);
  if (files.length > 0xffff || size > 0xffffffff) throw new RangeError("Too much for one zip file.");
  const out = new Uint8Array(size);
  const view = new DataView(out.buffer);
  const year = Math.min(Math.max(date.getFullYear() - 1980, 0), 127);
  const day = (year << 9) | ((date.getMonth() + 1) << 5) | date.getDate();
  const time = (date.getHours() << 11) | (date.getMinutes() << 5) | (date.getSeconds() >> 1);
  let at = 0;
  const u16 = (...values: number[]) => {
    for (const v of values) {
      view.setUint16(at, v, true);
      at += 2;
    }
  };
  const u32 = (...values: number[]) => {
    for (const v of values) {
      view.setUint32(at, v, true);
      at += 4;
    }
  };
  const put = (b: Uint8Array) => {
    out.set(b, at);
    at += b.length;
  };
  // Version 2.0, names in UTF-8 (0x800), stored.
  const common = (f: (typeof files)[number]) => {
    u16(20, 0x800, 0, time, day);
    u32(f.crc, f.bytes.length, f.bytes.length);
    u16(f.name.length, 0);
  };
  for (const f of files) {
    f.at = at;
    u32(0x04034b50);
    common(f);
    put(f.name);
    put(f.bytes);
  }
  const directory = at;
  for (const f of files) {
    u32(0x02014b50);
    u16(20);
    common(f);
    u16(0, 0, 0);
    u32(0, f.at);
    put(f.name);
  }
  const length = at - directory;
  u32(0x06054b50);
  u16(0, 0, files.length, files.length);
  u32(length, directory);
  u16(0);
  return out;
}
