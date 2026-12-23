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
    expect(stored?.version).toBe(3);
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

describe("the panels", () => {
  it("starts with everything open", () => {
    const state = createUiStore().getState();
    expect(Object.values(state.regions).every(Boolean)).toBe(true);
    expect(state).toMatchObject({ toolsNarrow: false, onlyDrawing: false, shrunkPanels: [] });
  });

  it("closes the dock with its last section and opens it with the one asked for", () => {
    const store = createUiStore();
    const { setRegion } = store.getState();
    setRegion("layers", false);
    expect(store.getState().regions).toMatchObject({ dock: true, layers: false, properties: true });
    setRegion("properties", false);
    expect(store.getState().regions).toMatchObject({ dock: false, layers: false, properties: false });
    // Each tab of the closed dock opens what it names.
    setRegion("properties", true);
    expect(store.getState().regions).toMatchObject({ dock: true, layers: false, properties: true });
    setRegion("properties", false);
    // The dock opened as a whole with neither of them shows both.
    setRegion("dock", true);
    expect(store.getState().regions).toMatchObject({ dock: true, layers: true, properties: true });
  });

  it("remembers what is closed and shrunk, and opens all of it on request", () => {
    const store = createUiStore();
    store.getState().setRegion("tools", false);
    store.getState().setPanelShrunk("render", true);
    store.getState().setPanelSmall("tours", true);
    store.getState().setOnlyDrawing(true);
    expect(createUiStore().getState()).toMatchObject({
      regions: { tools: false },
      shrunkPanels: ["render"],
      smallPanels: ["tours"],
      onlyDrawing: true,
    });
    store.getState().showAllPanels();
    expect(createUiStore().getState()).toMatchObject({
      regions: { tools: true },
      shrunkPanels: [],
      smallPanels: [],
      onlyDrawing: false,
    });
  });

  it("does not keep what has the keyboard", () => {
    const store = createUiStore();
    store.getState().requestFocus("open:tools");
    store.getState().setRegion("tools", false);
    expect(storedUi()?.state).not.toHaveProperty("focusTarget");
  });

  it("drops stored values that make no sense", () => {
    expect(sanitize({ onlyDrawing: "yes", toolsNarrow: 1, shrunkPanels: "render", smallPanels: {} })).toEqual(
      {},
    );
    expect(sanitize({ shrunkPanels: ["render", "nothing", 4] })).toEqual({ shrunkPanels: ["render"] });
    expect(sanitize({ regions: { tools: false, dock: "no", nothing: false } }).regions).toMatchObject({
      tools: false,
      dock: true,
    });
    // A dock with neither of its sections would be an empty column.
    expect(sanitize({ regions: { layers: false, properties: false } }).regions).toMatchObject({
      dock: false,
    });
  });
});
