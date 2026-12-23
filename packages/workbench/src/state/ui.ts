import { isLanguageCode, type LanguageCode } from "@bidcad/i18n";
import type { View3dMode, View3dStyle } from "@bidcad/protocol";
import { createContext, useContext } from "react";
import { useStore } from "zustand";
import { createJSONStorage, persist, type StateStorage } from "zustand/middleware";
import { createStore } from "zustand/vanilla";

/** `system` follows the operating system; the default is `dark`. */
export type ThemePreference = "system" | "dark" | "light";
/** English is the default; `auto` follows the browser's preferred languages (a person's choice in Options). */
export type LanguagePreference = "auto" | LanguageCode;
/** Interface scale: the standard size, 125 %, 150 %, or `auto` (125 % on displays from 1920 px wide). */
export type UiScale = "100" | "125" | "150" | "auto";
export const UI_SCALES: readonly UiScale[] = ["100", "125", "150", "auto"];

/**
 * What the secondary button does on the canvas while a command runs: `timed` is Enter on a quick click
 * and the shortcut menu when held; `enter` is always Enter; `menu` is always the shortcut menu.
 */
export type RightClickMode = "timed" | "enter" | "menu";

/** How long the secondary button is held (ms) before `timed` shows the menu instead of Enter. */
export const RIGHT_CLICK_DELAY = { min: 100, max: 1500, initial: 250 } as const;

/**
 * The key of the interface preferences. BidCad writes two keys to `localStorage`, both namespaced with
 * `bidcad:`: this one and `bidcad:shortcuts` (the person's keyboard customizations, see
 * `workbench/shortcuts/store.ts`).
 */
export const STORAGE_KEY = "bidcad:ui";
const STORAGE_VERSION = 3;
/** The height of the Layers part before version 2: a stored one that was never dragged. */
const FIRST_LAYERS_HEIGHT = 220;

/** Size limits of the resizable regions, in CSS pixels. */
export const LAYOUT_LIMITS = {
  toolSetsWidth: { min: 160, max: 360, initial: 220 },
  dockWidth: { min: 200, max: 480, initial: 360 },
  layersHeight: { min: 80, max: 600, initial: 440 },
} as const;

export type LayoutKey = keyof typeof LAYOUT_LIMITS;

/** The plan and the 3D view side by side: the share of the plan, its side, and whether both were open. */
export interface SplitPrefs {
  ratio: number;
  swap: boolean;
  open: boolean;
}

/** The styles of the modes of the 3D view that have some, by mode. */
export const MODE_STYLES = {
  wireframe: ["wireframe", "visibleLines", "hiddenLine"],
  solid: ["flat", "xRay"],
  materials: ["shaded", "shadedEdges", "white"],
} as const satisfies Partial<Record<View3dMode, readonly View3dStyle[]>>;
export type StyledMode = keyof typeof MODE_STYLES;

/** How the 3D view shows the model: the mode, and the style each mode was used with. */
export type ModePrefs = { mode: View3dMode } & Record<StyledMode, View3dStyle>;

/**
 * The parts of the workbench a person can close and bring back (REGLAS R-53): the tools on the left, the
 * dock on the right and its two parts, the command line's history lines and what lies over the 3D view.
 */
export const REGION_KEYS = [
  "tools",
  "dock",
  "layers",
  "properties",
  "commandHistory",
  "view3dToolbar",
  "viewCube",
  "navigation",
] as const;

export type RegionKey = (typeof REGION_KEYS)[number];
/** `true`: open. */
export type Regions = Readonly<Record<RegionKey, boolean>>;

/** The palettes over the 3D view: each shrinks to its title; rendering and tours also have a small form. */
export const PALETTES_3D = [
  "fromPlan",
  "components",
  "materials",
  "render",
  "tours",
  "storeys",
  "colour",
] as const;
export type Palette3d = (typeof PALETTES_3D)[number];

const ALL_OPEN: Regions = {
  tools: true,
  dock: true,
  layers: true,
  properties: true,
  commandHistory: true,
  view3dToolbar: true,
  viewCube: true,
  navigation: true,
};

/**
 * The regions with one opened or closed. The dock never stands empty: closing its last section closes the
 * dock, a section asked for opens the dock with it, and the dock opened with neither shows both.
 */
export function withRegion(regions: Regions, key: RegionKey, open: boolean): Regions {
  const next: Record<RegionKey, boolean> = { ...regions, [key]: open };
  if (open && (key === "layers" || key === "properties")) next.dock = true;
  if (!next.layers && !next.properties) {
    if (key === "dock" && open) {
      next.layers = true;
      next.properties = true;
    } else next.dock = false;
  }
  return next;
}

/** The smallest and the largest share of the plan the engine takes. */
const SPLIT_RATIO = { min: 0.1, max: 0.9 } as const;

interface UiData {
  theme: ThemePreference;
  language: LanguagePreference;
  toolSetsWidth: number;
  dockWidth: number;
  layersHeight: number;
  rightClick: RightClickMode;
  rightClickDelay: number;
  uiScale: UiScale;
  split: SplitPrefs;
  mode3d: ModePrefs;
  regions: Regions;
  /** The tools on the left as one column of icons. */
  toolsNarrow: boolean;
  /** Everything but the drawing is out of sight; what was open stays as it was underneath. */
  onlyDrawing: boolean;
  /** 3D palettes shrunk to their title. */
  shrunkPanels: readonly Palette3d[];
  /** 3D palettes in their small form. */
  smallPanels: readonly Palette3d[];
}

export interface UiState extends UiData {
  /** The control that is to take the keyboard focus as soon as it shows (never stored). */
  focusTarget: string | null;
  requestFocus: (target: string | null) => void;
  setRegion: (key: RegionKey, open: boolean) => void;
  setToolsNarrow: (narrow: boolean) => void;
  setOnlyDrawing: (on: boolean) => void;
  setPanelShrunk: (panel: Palette3d, shrunk: boolean) => void;
  setPanelSmall: (panel: Palette3d, small: boolean) => void;
  /** Every region open, in its full form, and nothing hidden. */
  showAllPanels: () => void;
  setTheme: (theme: ThemePreference) => void;
  setLanguage: (language: LanguagePreference) => void;
  /** Sets a region size, clamped to its limits. */
  setLayout: (key: LayoutKey, value: number) => void;
  setRightClick: (mode: RightClickMode, delay?: number) => void;
  setUiScale: (scale: UiScale) => void;
}

export const UI_DEFAULTS: UiData = {
  theme: "dark",
  language: "en",
  toolSetsWidth: LAYOUT_LIMITS.toolSetsWidth.initial,
  dockWidth: LAYOUT_LIMITS.dockWidth.initial,
  layersHeight: LAYOUT_LIMITS.layersHeight.initial,
  rightClick: "timed",
  rightClickDelay: RIGHT_CLICK_DELAY.initial,
  uiScale: "100",
  split: { ratio: 0.5, swap: false, open: false },
  mode3d: { mode: "materials", wireframe: "wireframe", solid: "flat", materials: "shaded" },
  regions: ALL_OPEN,
  toolsNarrow: false,
  onlyDrawing: false,
  shrunkPanels: [],
  smallPanels: [],
};

export function clampRightClickDelay(value: number): number {
  if (!Number.isFinite(value)) return RIGHT_CLICK_DELAY.initial;
  return Math.min(RIGHT_CLICK_DELAY.max, Math.max(RIGHT_CLICK_DELAY.min, Math.round(value)));
}

export function clampLayout(key: LayoutKey, value: number): number {
  const { min, max, initial } = LAYOUT_LIMITS[key];
  if (!Number.isFinite(value)) return initial;
  return Math.min(max, Math.max(min, Math.round(value)));
}

/** Storage that never throws (private windows and blocked site data make the real one throw). */
export const safeStorage: StateStorage = {
  getItem(name) {
    try {
      return localStorage.getItem(name);
    } catch {
      return null;
    }
  },
  setItem(name, value) {
    try {
      localStorage.setItem(name, value);
    } catch {
      // Not persisted; the in-memory state keeps working.
    }
  },
  removeItem(name) {
    try {
      localStorage.removeItem(name);
    } catch {
      // Nothing to remove.
    }
  },
};

/** Keeps only valid values from untrusted persisted data; everything else falls back to the defaults. */
export function sanitize(persisted: unknown): Partial<UiData> {
  if (typeof persisted !== "object" || persisted === null) return {};
  const data = persisted as Record<string, unknown>;
  const out: Partial<UiData> = {};
  if (data.theme === "system" || data.theme === "dark" || data.theme === "light") out.theme = data.theme;
  if (data.language === "auto" || isLanguageCode(data.language)) out.language = data.language;
  for (const key of Object.keys(LAYOUT_LIMITS) as LayoutKey[]) {
    const value = data[key];
    if (typeof value === "number") out[key] = clampLayout(key, value);
  }
  if (data.rightClick === "timed" || data.rightClick === "enter" || data.rightClick === "menu") {
    out.rightClick = data.rightClick;
  }
  if (UI_SCALES.some((scale) => scale === data.uiScale)) out.uiScale = data.uiScale as UiScale;
  if (typeof data.rightClickDelay === "number")
    out.rightClickDelay = clampRightClickDelay(data.rightClickDelay);
  if (typeof data.split === "object" && data.split !== null) {
    const { ratio, swap, open } = data.split as Record<string, unknown>;
    out.split = {
      ratio:
        typeof ratio === "number" && Number.isFinite(ratio)
          ? Math.min(SPLIT_RATIO.max, Math.max(SPLIT_RATIO.min, ratio))
          : UI_DEFAULTS.split.ratio,
      swap: swap === true,
      open: open === true,
    };
  }
  if (typeof data.mode3d === "object" && data.mode3d !== null) {
    const { mode, ...styles } = data.mode3d as Record<string, unknown>;
    const next: ModePrefs = { ...UI_DEFAULTS.mode3d };
    for (const m of Object.keys(MODE_STYLES) as StyledMode[]) {
      if (mode === m) next.mode = m;
      next[m] = MODE_STYLES[m].find((s) => s === styles[m]) ?? next[m];
    }
    if (mode === "rendered") next.mode = mode;
    out.mode3d = next;
  }
  if (typeof data.regions === "object" && data.regions !== null) {
    const stored = data.regions as Record<string, unknown>;
    const regions: Record<RegionKey, boolean> = { ...ALL_OPEN };
    // Only a stored `false` closes a region: anything unreadable leaves it where it can be seen.
    for (const key of REGION_KEYS) regions[key] = stored[key] !== false;
    // A dock with neither of its sections would be an empty column.
    if (!regions.layers && !regions.properties) regions.dock = false;
    out.regions = regions;
  }
  if (typeof data.toolsNarrow === "boolean") out.toolsNarrow = data.toolsNarrow;
  if (typeof data.onlyDrawing === "boolean") out.onlyDrawing = data.onlyDrawing;
  for (const key of ["shrunkPanels", "smallPanels"] as const) {
    const list = data[key];
    if (Array.isArray(list)) out[key] = PALETTES_3D.filter((panel) => list.includes(panel));
  }
  return out;
}

const withPanel = (list: readonly Palette3d[], panel: Palette3d, listed: boolean): readonly Palette3d[] =>
  PALETTES_3D.filter((p) => (p === panel ? listed : list.includes(p)));

/** The values a host may set when it creates the workbench. */
export interface UiInitial {
  theme?: ThemePreference | undefined;
  language?: LanguagePreference | undefined;
}

/**
 * One store per mounted workbench: the preferences are persisted under `bidcad:ui`, but nothing is
 * shared through module state, so several workbenches (or none) can live on a page.
 */
export function createUiStore(initial: UiInitial = {}) {
  const store = createStore<UiState>()(
    persist(
      (set) => ({
        ...UI_DEFAULTS,
        focusTarget: null,
        requestFocus: (focusTarget) => set({ focusTarget }),
        setRegion: (key, open) => set((s) => ({ regions: withRegion(s.regions, key, open) })),
        setToolsNarrow: (toolsNarrow) =>
          set((s) => ({ toolsNarrow, regions: { ...s.regions, tools: true } })),
        setOnlyDrawing: (onlyDrawing) => set({ onlyDrawing }),
        setPanelShrunk: (panel, shrunk) =>
          set((s) => ({ shrunkPanels: withPanel(s.shrunkPanels, panel, shrunk) })),
        setPanelSmall: (panel, small) =>
          set((s) => ({ smallPanels: withPanel(s.smallPanels, panel, small) })),
        showAllPanels: () =>
          set({
            regions: ALL_OPEN,
            toolsNarrow: false,
            onlyDrawing: false,
            shrunkPanels: [],
            smallPanels: [],
          }),
        setTheme: (theme) => set({ theme }),
        setLanguage: (language) => set({ language }),
        setLayout: (key, value) => set({ [key]: clampLayout(key, value) }),
        setUiScale: (uiScale) => set({ uiScale }),
        setRightClick: (rightClick, delay) =>
          set(
            delay === undefined
              ? { rightClick }
              : { rightClick, rightClickDelay: clampRightClickDelay(delay) },
          ),
      }),
      {
        name: STORAGE_KEY,
        version: STORAGE_VERSION,
        storage: createJSONStorage(() => safeStorage),
        partialize: (state): UiData => ({
          theme: state.theme,
          language: state.language,
          toolSetsWidth: state.toolSetsWidth,
          dockWidth: state.dockWidth,
          layersHeight: state.layersHeight,
          rightClick: state.rightClick,
          rightClickDelay: state.rightClickDelay,
          uiScale: state.uiScale,
          split: state.split,
          mode3d: state.mode3d,
          regions: state.regions,
          toolsNarrow: state.toolsNarrow,
          onlyDrawing: state.onlyDrawing,
          shrunkPanels: state.shrunkPanels,
          smallPanels: state.smallPanels,
        }),
        // Older versions are migrated here; unknown shapes reset to the defaults.
        migrate: (persisted, version) => {
          const data: UiData = { ...UI_DEFAULTS, ...sanitize(persisted) };
          // The layers list grew: the old default is not a height the person chose.
          if (version < 2 && data.layersHeight === FIRST_LAYERS_HEIGHT) {
            data.layersHeight = UI_DEFAULTS.layersHeight;
          }
          return data;
        },
        merge: (persisted, current) => ({ ...current, ...sanitize(persisted) }),
      },
    ),
  );
  // Values chosen by the host win over the stored ones.
  if (initial.theme !== undefined) store.setState({ theme: initial.theme });
  if (initial.language !== undefined) store.setState({ language: initial.language });
  return store;
}

export type UiStore = ReturnType<typeof createUiStore>;

export const UiStoreContext = createContext<UiStore | null>(null);

/** The store of the nearest workbench scope. */
export function useUiStore(): UiStore {
  const store = useContext(UiStoreContext);
  if (store === null) throw new Error("useUiStore must be used inside a BidCad scope");
  return store;
}

/** Selects from the preferences of the nearest workbench scope. */
export function useUi<T>(selector: (state: UiState) => T): T {
  return useStore(useUiStore(), selector);
}
