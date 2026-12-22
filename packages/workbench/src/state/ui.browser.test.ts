import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resetStorage, storedUi } from "../../test/helpers.ts";
import { resolveTheme } from "./theme.ts";
import {
  clampLayout,
  createUiStore,
  LAYOUT_LIMITS,
  STORAGE_KEY,
  safeStorage,
  sanitize,
  UI_DEFAULTS,
} from "./ui.ts";

beforeEach(() => resetStorage());
afterEach(() => {
  vi.restoreAllMocks();
  resetStorage();
});

describe("ui store", () => {
  it("starts with the defaults", () => {
    expect(createUiStore().getState()).toMatchObject(UI_DEFAULTS);
  });

  it("is namespaced under the bidcad: prefix", () => {
    expect(STORAGE_KEY).toBe("bidcad:ui");
  });

  it("clamps layout sizes to their limits", () => {
    const store = createUiStore();
    store.getState().setLayout("toolSetsWidth", 5);
    expect(store.getState().toolSetsWidth).toBe(LAYOUT_LIMITS.toolSetsWidth.min);
    store.getState().setLayout("dockWidth", 99999);
    expect(store.getState().dockWidth).toBe(LAYOUT_LIMITS.dockWidth.max);
    expect(clampLayout("layersHeight", Number.NaN)).toBe(LAYOUT_LIMITS.layersHeight.initial);
  });

  it("keeps the right-click setting, clamps its hold time and ignores bad stored values", () => {
    const store = createUiStore();
    expect(store.getState()).toMatchObject({ rightClick: "timed", rightClickDelay: 250 });
    store.getState().setRightClick("menu");
    expect(store.getState()).toMatchObject({ rightClick: "menu", rightClickDelay: 250 });
    store.getState().setRightClick("timed", 99999);
    expect(store.getState().rightClickDelay).toBe(1500);
    store.getState().setRightClick("timed", 1);
    expect(store.getState().rightClickDelay).toBe(100);
    expect(storedUi()?.state).toMatchObject({ rightClick: "timed", rightClickDelay: 100 });
    expect(sanitize({ rightClick: "sideways", rightClickDelay: "slow" })).toEqual({});
    expect(sanitize({ rightClick: "enter", rightClickDelay: 400.4 })).toEqual({
      rightClick: "enter",
      rightClickDelay: 400,
    });
  });

  it("persists choices as versioned JSON", () => {
    const store = createUiStore();
    store.getState().setTheme("light");
    store.getState().setLanguage("es");
    store.getState().setLayout("dockWidth", 333);
    const stored = storedUi();
    expect(stored?.version).toBe(2);
    expect(stored?.state).toEqual({ ...UI_DEFAULTS, theme: "light", language: "es", dockWidth: 333 });
  });

  it("restores persisted choices on creation and ignores invalid values", () => {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        version: 1,
        state: { theme: "light", language: "xx", dockWidth: 1e9, toolSetsWidth: "wide" },
      }),
    );
    expect(createUiStore().getState()).toMatchObject({
      theme: "light",
      language: "en",
      dockWidth: LAYOUT_LIMITS.dockWidth.max,
      toolSetsWidth: LAYOUT_LIMITS.toolSetsWidth.initial,
    });
  });

  it("opens in English by default and keeps a stored language choice", () => {
    expect(createUiStore().getState().language).toBe("en");
    for (const language of ["es", "auto"] as const) {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({ version: 1, state: { language } }));
      expect(createUiStore().getState().language).toBe(language);
    }
  });

  it("lets the values chosen by the host win over the stored ones", () => {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({ version: 1, state: { theme: "light", language: "es" } }),
    );
    expect(createUiStore({ theme: "dark", language: "en" }).getState()).toMatchObject({
      theme: "dark",
      language: "en",
    });
  });

  it("keeps separate stores independent in memory", () => {
    const a = createUiStore();
    const b = createUiStore();
    a.getState().setTheme("light");
    expect(b.getState().theme).toBe("dark");
  });

  it("migrates an unknown older version to the defaults", () => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ version: 0, state: { theme: "dark", extra: 1 } }));
    expect(createUiStore().getState()).toMatchObject({ ...UI_DEFAULTS, theme: "dark" });
  });

  it("gives the taller layers list to whoever never dragged the old one, and keeps a chosen height", () => {
    const restore = (layersHeight: number) => {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({ version: 1, state: { layersHeight } }));
      return createUiStore().getState().layersHeight;
    };
    expect(restore(220)).toBe(LAYOUT_LIMITS.layersHeight.initial);
    expect(restore(300)).toBe(300);
  });

  it("survives corrupt stored data", () => {
    localStorage.setItem(STORAGE_KEY, "{not json");
    expect(createUiStore().getState()).toMatchObject(UI_DEFAULTS);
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
    const store = createUiStore();
    expect(() => store.getState().setTheme("dark")).not.toThrow();
    expect(store.getState().theme).toBe("dark");
  });
});

describe("theme", () => {
  it("resolves system from the system preference", () => {
    expect(resolveTheme("system", false)).toBe("dark");
    expect(resolveTheme("system", true)).toBe("light");
    expect(resolveTheme("light", false)).toBe("light");
    expect(resolveTheme("dark", true)).toBe("dark");
  });

  it("never touches the document element", () => {
    const store = createUiStore({ theme: "light" });
    store.getState().setTheme("dark");
    expect(document.documentElement.dataset.theme).toBeUndefined();
  });
});
