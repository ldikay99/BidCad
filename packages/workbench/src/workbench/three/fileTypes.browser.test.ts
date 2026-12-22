import { describe, expect, it } from "vitest";
import { encodePicture, fileSizeText } from "./fileTypes.ts";

async function png(): Promise<Blob> {
  const canvas = new OffscreenCanvas(64, 36);
  const context = canvas.getContext("2d");
  if (context === null) throw new Error("no 2D canvas");
  for (let x = 0; x < 64; x += 4) {
    context.fillStyle = `rgb(${x * 3} 80 200)`;
    context.fillRect(x, 0, 4, 36);
  }
  return canvas.convertToBlob({ type: "image/png" });
}

describe("picture file types", () => {
  it("writes JPEG and WebP from the PNG, at the same size, and keeps what it wrote", async () => {
    const picture = await png();
    expect(await encodePicture(picture, "png", 90)).toBe(picture);
    for (const type of ["jpeg", "webp"] as const) {
      const file = await encodePicture(picture, type, 90);
      expect(file.type).toBe(`image/${type}`);
      const image = await createImageBitmap(file);
      expect([image.width, image.height]).toEqual([64, 36]);
      image.close();
      expect(await encodePicture(picture, type, 90)).toBe(file);
      expect(await encodePicture(picture, type, 60)).not.toBe(file);
    }
  });

  it("fails on something that is not a picture, and tries again the next time", async () => {
    const broken = new Blob(["no picture"], { type: "image/png" });
    await expect(encodePicture(broken, "jpeg", 90)).rejects.toThrow();
    await expect(encodePicture(broken, "jpeg", 90)).rejects.toThrow();
  });

  it("says the size in kilobytes or megabytes", () => {
    expect(fileSizeText(12, "en")).toBe("1 kB");
    expect(fileSizeText(820_300, "en")).toBe("820 kB");
    expect(fileSizeText(1_440_000, "en")).toBe("1.4 MB");
  });
});
