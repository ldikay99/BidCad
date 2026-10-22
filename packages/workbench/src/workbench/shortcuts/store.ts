import type { CommandInfo } from "@bidcad/engine-client";
import { useStore } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../engine/index.ts";
import { safeStorage } from "../../state/ui.ts";
import {
  type ActionId,
  type BindingProblem,
  bind,
  isActionId,
  isBindable,
  type KeymapOverrides,
  normalizeChord,
} from "./keymap.ts";

/** The person's keyboard customizations live under this `localStorage` key. */
export const SHORTCUTS_STORAGE_KEY = "bidcad:shortcuts";
const STORAGE_VERSION = 1;
/** Most customized chords kept (stored data is untrusted). */
const MAX_OVERRIDES = 500;

export interface ShortcutState {
  overrides: KeymapOverrides;
  /**
   * Bind a chord to an action. A chord that runs another action is refused with the conflict unless
   * `replace`; reserved chords and plain keys are always refused.
   */
  bind(
    commands: readonly CommandInfo[],
    chord: string,
    action: ActionId,
    replace?: boolean,
  ): BindingProblem | null;
  /** The chord does nothing (also a built-in one). */
  unbind(chord: string): void;
  /** The chord goes back to its built-in or registry action. */
  reset(chord: string): void;
  resetAll(): void;
}

export type ShortcutStore = StoreApi<ShortcutState>;

/** Keeps only valid entries from untrusted persisted data. */
export function sanitizeOverrides(persisted: unknown): KeymapOverrides {
  if (typeof persisted !== "object" || persisted === null) return {};
  const raw = (persisted as { overrides?: unknown }).overrides;
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return {};
  const out: Record<string, ActionId | null> = {};
  for (const [chord, action] of Object.entries(raw).slice(0, MAX_OVERRIDES)) {
    if (chord.length > 64 || normalizeChord(chord) !== chord || !isBindable(chord)) continue;
    if (action === null || isActionId(action)) out[chord] = action;
  }
  return out;
}

/** One store per workbench; the customizations are persisted (and shared by workbenches of a page). */
export function createShortcutStore(): ShortcutStore {
  return createStore<ShortcutState>()(
    persist(
      (set, get) => ({
        overrides: {},
        bind(commands, chord, action, replace = false) {
          const r = bind(commands, get().overrides, chord, action, replace);
          if (r.problem === null) set({ overrides: r.overrides });
          return r.problem;
        },
        unbind(chord) {
          const name = normalizeChord(chord);
          set((s) => ({ overrides: { ...s.overrides, [name]: null } }));
        },
        reset(chord) {
          const name = normalizeChord(chord);
          set((s) => {
            const { [name]: _gone, ...rest } = s.overrides;
            return { overrides: rest };
          });
        },
        resetAll() {
          set({ overrides: {} });
        },
      }),
      {
        name: SHORTCUTS_STORAGE_KEY,
        version: STORAGE_VERSION,
        storage: createJSONStorage(() => safeStorage),
        partialize: (s) => ({ overrides: s.overrides }),
        migrate: (persisted) => ({ overrides: sanitizeOverrides(persisted) }),
        merge: (persisted, current) => ({ ...current, overrides: sanitizeOverrides(persisted) }),
      },
    ),
  );
}

const stores = new WeakMap<EngineSession, ShortcutStore>();

/** The keyboard customizations of a workbench (created on first use). */
export function shortcutStoreOf(session: EngineSession): ShortcutStore {
  let store = stores.get(session);
  if (store === undefined) {
    store = createShortcutStore();
    stores.set(session, store);
  }
  return store;
}

/** Selects from a workbench's keyboard customizations. */
export function useShortcuts<T>(session: EngineSession, selector: (state: ShortcutState) => T): T {
  return useStore(shortcutStoreOf(session), selector);
}
