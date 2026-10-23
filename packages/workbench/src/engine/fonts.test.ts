import { createFakeEngine } from "@bidcad/engine-client/testing";
import { describe, expect, it } from "vitest";
import { availableFontFamilies, startFonts } from "./fonts.ts";

describe("workbench fonts", () => {
  it("offers the bundled families first, then fonts registered from elsewhere", async () => {
    const engine = createFakeEngine({ fonts: ["arial", "LiberationSans-Regular.ttf", "My Local Font"] });
    const families = await availableFontFamilies(engine);
    expect(families.slice(0, 3)).toEqual(["Liberation Sans", "Liberation Serif", "Liberation Mono"]);
    expect(families.at(-1)).toBe("my local font");
    expect(families).not.toContain("arial");
    expect(await availableFontFamilies(null)).toContain("Noto Sans SC");
  });

  it("registers the startup set with the engine, then asks what the drawings need", async () => {
    const engine = createFakeEngine();
    const files: string[] = [];
    const loader = startFonts(engine, {
      baseUrl: "https://example.test/fonts/",
      fetch: async (url) => {
        files.push(url.slice(url.lastIndexOf("/") + 1));
        return new Response(new Uint8Array([0, 1, 0, 0]));
      },
    });
    await loader.idle();
    loader.stop();
    expect(files).toEqual([
      "LiberationSans-Regular.ttf",
      "LiberationSerif-Regular.ttf",
      "LiberationMono-Regular.ttf",
    ]);
    expect(engine.callsOf("fonts.register").map((c) => (c.params as { name: string }).name)).toEqual(files);
    expect(engine.callsOf("fonts.needs")).toHaveLength(1);
  });
});
