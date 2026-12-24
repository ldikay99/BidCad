import { describe, expect, it } from "vitest";
import { PictureCache, THUMB_SIDE } from "./pictures.ts";
import { fakeReader, fakeSet } from "./testing.ts";

const ONE = THUMB_SIDE * Math.round((THUMB_SIDE * 2) / 3) * 4;

describe("the pictures of the strip", () => {
  it("asks once for what it keeps and frees the oldest beyond its limit", async () => {
    const reader = fakeReader({ sheets: fakeSet(10) });
    const pictures = new PictureCache(reader, ONE * 3);
    for (const sheet of [1, 2, 3]) await pictures.get(sheet);
    await pictures.get(1);
    expect(reader.asked.map(([s]) => s)).toEqual([1, 2, 3]);
    await pictures.get(4);
    expect(pictures.size).toBe(3);
    // 2 was the longest unused.
    expect(pictures.peek(2)).toBeUndefined();
    expect(pictures.peek(1)).toBeDefined();
  });

  it("keeps the newest even when it is larger than the limit", async () => {
    const pictures = new PictureCache(fakeReader({ sheets: fakeSet(2) }), 1);
    await pictures.get(1);
    await pictures.get(2);
    expect(pictures.size).toBe(1);
    expect(pictures.peek(2)).toBeDefined();
  });
});
