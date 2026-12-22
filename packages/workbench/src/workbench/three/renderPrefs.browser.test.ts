import { beforeEach, describe, expect, it } from "vitest";
import { createRenderPrefs, RENDER_STORAGE_KEY, sanitizeRender } from "./renderPrefs.ts";

beforeEach(() => localStorage.removeItem(RENDER_STORAGE_KEY));

const sizes = (store: ReturnType<typeof createRenderPrefs>) =>
  store.getState().saved.map((s) => [s.name, s.width, s.height]);

describe("remembered picture choices", () => {
  it("saves, uses, renames and deletes own sizes, and remembers them", () => {
    const store = createRenderPrefs();
    store.getState().choose("custom");
    store.getState().setCustom({ width: 2000, height: 1500 });
    store.getState().saveSize("  Poster  ");
    store.getState().setCustom({ width: 800 });
    store.getState().saveSize("Web banner");
    // The same name again replaces the size.
    store.getState().saveSize("poster");
    store.getState().saveSize("   ");
    expect(sizes(store)).toEqual([
      ["poster", 800, 1500],
      ["Web banner", 800, 1500],
    ]);
    const [first, second] = store.getState().saved;
    store.getState().renameSize(first?.id ?? "", "Flyer");
    store.getState().renameSize(second?.id ?? "", "");
    store.getState().choose("wide");
    store.getState().applySize(second?.id ?? "");
    expect(store.getState()).toMatchObject({ shape: "custom", custom: { width: 800, height: 1500 } });

    // Another workbench on this computer finds them.
    const again = createRenderPrefs();
    expect(sizes(again)).toEqual([
      ["Flyer", 800, 1500],
      ["Web banner", 800, 1500],
    ]);
    expect(again.getState().shape).toBe("custom");
    again.getState().deleteSize(first?.id ?? "");
    expect(sizes(createRenderPrefs())).toEqual([["Web banner", 800, 1500]]);
  });

  it("turns a shape round, and an own size by swapping its sides", () => {
    const store = createRenderPrefs();
    store.getState().turn();
    expect(store.getState().turned).toBe(true);
    store.getState().choose("a4");
    expect(store.getState().turned).toBe(false);
    store.getState().choose("custom");
    store.getState().turn();
    expect(store.getState().custom).toEqual({ width: 900, height: 1600 });
  });

  it("remembers the choices but not the ticked cameras nor the view", () => {
    const store = createRenderPrefs();
    store.setState({
      device: "card",
      fileType: "webp",
      thirds: true,
      cameras: ["2F"],
      view: { width: 10, height: 10 },
    });
    const stored = JSON.parse(localStorage.getItem(RENDER_STORAGE_KEY) ?? "{}");
    expect(stored.state).toMatchObject({ device: "card", fileType: "webp", thirds: true });
    expect(Object.keys(stored.state)).not.toContain("cameras");
    expect(Object.keys(stored.state)).not.toContain("view");
    expect(createRenderPrefs().getState().cameras).toEqual([""]);
  });

  it("keeps only valid values of what was stored", () => {
    expect(
      sanitizeRender({
        shape: "round",
        resolution: "s9999",
        custom: { width: 0, height: 100 },
        fileType: "gif",
        jpegQuality: 7,
        webpQuality: Number.NaN,
        turned: "yes",
        device: "cluster",
        saved: [
          { id: "a", name: "Fine", width: 100, height: 200 },
          { id: "a", name: "Same id", width: 100, height: 200 },
          { id: "b", name: "", width: 100, height: 200 },
          { id: "c", name: "Huge", width: 1e9, height: 200 },
          null,
        ],
      }),
    ).toEqual({ jpegQuality: 50, saved: [{ id: "a", name: "Fine", width: 100, height: 200 }] });
    expect(sanitizeRender("nonsense")).toEqual({});
    localStorage.setItem(RENDER_STORAGE_KEY, "{broken");
    expect(createRenderPrefs().getState().shape).toBe("wide");
  });
});
