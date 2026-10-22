import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resetUi } from "../../test/helpers.ts";
import { applyTheme, resolveTheme, startThemeSync } from "./theme.ts";
import { clampLayout, LAYOUT_LIMITS, STORAGE_KEY, safeStorage, sanitize, UI_DEFAULTS, useUi } from "./ui.ts";

beforeEach(() => resetUi("auto"));
afterEach(() => {
  vi.restoreAllMocks();
});

describe("ui store", () => {
  it("starts with the defaults", () => {
    expect(useUi.getState()).toMatchObject(UI_DEFAULTS);
  });

  it("clamps layout sizes to their limits", () => {
    useUi.getState().setLayout("toolSetsWidth", 5);
    expect(useUi.getState().toolSetsWidth).toBe(LAYOUT_LIMITS.toolSetsWidth.min);
    useUi.getState().setLayout("dockWidth", 99999);
    expect(useUi.getState().dockWidth).toBe(LAYOUT_LIMITS.dockWidth.max);
    expect(clampLayout("layersHeight", Number.NaN)).toBe(LAYOUT_LIMITS.layersHeight.initial);
  });

  it("persists choices as versioned JSON", () => {
    useUi.getState().setTheme("light");
    useUi.getState().setLanguage("es");
    useUi.getState().setLayout("dockWidth", 333);
    const stored = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "null");
    expect(stored.version).toBe(1);
    expect(stored.state).toEqual({ ...UI_DEFAULTS, theme: "light", language: "es", dockWidth: 333 });
  });

  it("restores persisted choices and ignores invalid values", async () => {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        version: 1,
        state: { theme: "light", language: "xx", dockWidth: 1e9, toolSetsWidth: "wide" },
      }),
    );
    await useUi.persist.rehydrate();
    expect(useUi.getState()).toMatchObject({
      theme: "light",
      language: "auto",
      dockWidth: LAYOUT_LIMITS.dockWidth.max,
      toolSetsWidth: LAYOUT_LIMITS.toolSetsWidth.initial,
    });
  });

  it("migrates an unknown older version to the defaults", async () => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ version: 0, state: { theme: "dark", extra: 1 } }));
    await useUi.persist.rehydrate();
    expect(useUi.getState()).toMatchObject({ ...UI_DEFAULTS, theme: "dark" });
  });

  it("survives corrupt stored data", async () => {
    localStorage.setItem(STORAGE_KEY, "{not json");
    await useUi.persist.rehydrate();
    expect(useUi.getState()).toMatchObject(UI_DEFAULTS);
  });

  it("sanitize drops anything that is not a plain object", () => {
    expect(sanitize(null)).toEqual({});
    expect(sanitize("dark")).toEqual({});
    expect(sanitize({ theme: "blue" })).toEqual({});
  });
});

describe("safeStorage", () => {
  it("never throws when site data is blocked", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new DOMException("blocked", "SecurityError");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new DOMException("quota", "QuotaExceededError");
    });
    vi.spyOn(Storage.prototype, "removeItem").mockImplementation(() => {
      throw new DOMException("blocked", "SecurityError");
    });
    expect(safeStorage.getItem("k")).toBeNull();
    expect(() => safeStorage.setItem("k", "v")).not.toThrow();
    expect(() => safeStorage.removeItem("k")).not.toThrow();
    expect(() => useUi.getState().setTheme("dark")).not.toThrow();
    expect(useUi.getState().theme).toBe("dark");
  });
});

describe("theme", () => {
  it("resolves auto from the system preference", () => {
    expect(resolveTheme("auto", false)).toBe("dark");
    expect(resolveTheme("auto", true)).toBe("light");
    expect(resolveTheme("light", false)).toBe("light");
    expect(resolveTheme("dark", true)).toBe("dark");
  });

  it("writes data-theme, and removes it for auto", () => {
    applyTheme("light");
    expect(document.documentElement.dataset.theme).toBe("light");
    applyTheme("auto");
    expect(document.documentElement.dataset.theme).toBeUndefined();
  });

  it("keeps <html data-theme> in step with the store", () => {
    useUi.getState().setTheme("light");
    const stop = startThemeSync();
    expect(document.documentElement.dataset.theme).toBe("light");
    useUi.getState().setTheme("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
    stop();
    useUi.getState().setTheme("light");
    expect(document.documentElement.dataset.theme).toBe("dark");
  });
});
