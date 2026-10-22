import { isLanguageCode, type LanguageCode } from "@bidcad/i18n";
import { createContext, useContext } from "react";
import { useStore } from "zustand";
import { createJSONStorage, persist, type StateStorage } from "zustand/middleware";
import { createStore } from "zustand/vanilla";

/** `system` follows the operating system (dark when it has no preference). */
export type ThemePreference = "system" | "dark" | "light";
/** `auto` picks from the browser's preferred languages. */
export type LanguagePreference = "auto" | LanguageCode;

/** The only key BidCad writes to `localStorage`; every key is namespaced with `bidcad:`. */
export const STORAGE_KEY = "bidcad:ui";
const STORAGE_VERSION = 1;

/** Size limits of the resizable regions, in CSS pixels. */
export const LAYOUT_LIMITS = {
  toolSetsWidth: { min: 160, max: 360, initial: 220 },
  dockWidth: { min: 200, max: 480, initial: 280 },
  layersHeight: { min: 80, max: 600, initial: 220 },
} as const;

export type LayoutKey = keyof typeof LAYOUT_LIMITS;

interface UiData {
  theme: ThemePreference;
  language: LanguagePreference;
  toolSetsWidth: number;
  dockWidth: number;
  layersHeight: number;
}

export interface UiState extends UiData {
  setTheme: (theme: ThemePreference) => void;
  setLanguage: (language: LanguagePreference) => void;
  /** Sets a region size, clamped to its limits. */
  setLayout: (key: LayoutKey, value: number) => void;
}

export const UI_DEFAULTS: UiData = {
  theme: "system",
  language: "auto",
  toolSetsWidth: LAYOUT_LIMITS.toolSetsWidth.initial,
  dockWidth: LAYOUT_LIMITS.dockWidth.initial,
  layersHeight: LAYOUT_LIMITS.layersHeight.initial,
};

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
  return out;
}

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
        setTheme: (theme) => set({ theme }),
        setLanguage: (language) => set({ language }),
        setLayout: (key, value) => set({ [key]: clampLayout(key, value) }),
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
        }),
        // Older versions are migrated here; unknown shapes reset to the defaults.
        migrate: (persisted) => ({ ...UI_DEFAULTS, ...sanitize(persisted) }),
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
