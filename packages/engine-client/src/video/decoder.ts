// What a decoder needs to know before the first image, for the containers that say it in a place of its own.
import type { Description } from "./muxer.ts";

/** Bits of bytes, from the top. */
function reader(b: Uint8Array): (n: number) => number {
  let at = 0;
  return (n) => {
    let v = 0;
    for (let i = 0; i < n; i++, at++) v = v * 2 + (((b[at >> 3] ?? 0) >> (7 - (at & 7))) & 1);
    return v;
  };
}

/** The sequence header of an AV1 image that stands alone: with its own head, and what is in it. */
function sequence(image: Uint8Array): { all: Uint8Array; body: Uint8Array } | null {
  let at = 0;
  while (at < image.length) {
    const head = image[at] ?? 0;
    let from = at + ((head & 4) !== 0 ? 2 : 1);
    let size = image.length - from;
    if ((head & 2) !== 0) {
      size = 0;
      for (let i = 0; i < 8; i++) {
        const b = image[from++] ?? 0;
        size += (b & 127) * 2 ** (7 * i);
        if (b < 128) break;
      }
    }
    const end = from + size;
    if (end > image.length) return null;
    if (((head >> 3) & 15) === 1) return { all: image.slice(at, end), body: image.subarray(from, end) };
    at = end;
  }
  return null;
}

/** `av1C`. Encoders of browsers do not give it: it is told by the codec's name and the first image. */
export function av1Config(codec: string, first: Uint8Array): Uint8Array {
  const [, named, level, depth] = codec.split(".");
  let profile = Number(named) || 0;
  let idx = Number.parseInt(level ?? "", 10) || 0;
  let tier = level?.endsWith("H") ? 1 : 0;
  const found = sequence(first);
  if (found) {
    const bits = reader(found.body);
    profile = bits(3);
    bits(1);
    if (bits(1) === 1) {
      idx = bits(5);
      tier = 0;
    } else if (bits(1) === 0) {
      // (With times in it the level stands further on; the name says it too.)
      bits(1 + 5 + 12);
      idx = bits(5);
      tier = idx > 7 ? bits(1) : 0;
    }
  }
  const deep = Number(depth) > 8 ? 0x40 : 0;
  const head = [0x81, (profile << 5) | idx, (tier << 7) | deep | 0x0c, 0];
  return Uint8Array.from([...head, ...(found?.all ?? [])]);
}

/** `vpcC`, without what every such box begins with. */
export function vp9Config(codec: string, color: Description["color"]): Uint8Array {
  const [, profile = 0, level = 0, depth = 8] = codec.split(".").map((v) => Number(v) || 0);
  // Colour for blocks of two by two pixels, taken where their first one is.
  const shape = (depth << 4) | (1 << 1) | (color.full ? 1 : 0);
  return Uint8Array.from([profile, level, shape, color.primaries, color.transfer, color.matrix, 0, 0]);
}
