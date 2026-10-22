import { createContext, type ReactNode, useContext, useEffect, useState } from "react";
import { useStore } from "zustand";
import { createStore, type StoreApi } from "zustand/vanilla";
import { activeDocument, type EngineSession, useEngineSession } from "../../engine/index.ts";
import { num } from "../dialogs/common/json.ts";
import { readVars } from "../dialogs/common/vars.ts";
import { isLengthType, type LengthType } from "./format.ts";

/** How the active drawing shows lengths: its LUNITS and LUPREC (the interface only formats with them). */
export interface DrawingUnitsState {
  lengthType: LengthType;
  precision: number;
}

export const DEFAULT_UNITS: DrawingUnitsState = { lengthType: 2, precision: 4 };

/** Read-only defaults for components rendered without a workbench around them. */
const OUTSIDE_WORKBENCH = createStore<DrawingUnitsState>()(() => DEFAULT_UNITS);

/** The wait after the drawing changed before its units are read again. */
const REFRESH_DELAY_MS = 250;

interface UnitsContextValue {
  store: StoreApi<DrawingUnitsState>;
  /** Reads the units again now (after the Units dialog applied). */
  refresh: () => Promise<void>;
}

const UnitsContext = createContext<UnitsContextValue | null>(null);

/** The drawing's length units, or `null` when the engine did not answer (the readout then keeps what it shows). */
async function readUnits(session: EngineSession): Promise<DrawingUnitsState | null> {
  const vars = await readVars(session, ["LUNITS", "LUPREC"]);
  if (vars.LUNITS === undefined || vars.LUPREC === undefined) return null;
  const type = num(vars.LUNITS, DEFAULT_UNITS.lengthType);
  const precision = num(vars.LUPREC, DEFAULT_UNITS.precision);
  return {
    lengthType: isLengthType(type) ? type : DEFAULT_UNITS.lengthType,
    precision: Math.min(8, Math.max(0, Math.trunc(precision))),
  };
}

/**
 * Mirrors the active drawing's length units for the coordinate readout. They are read when a drawing
 * becomes active and after it changed (a Units dialog, a typed command, an undo), never on pointer moves.
 */
export function DrawingUnitsProvider({ children }: { children: ReactNode }) {
  const session = useEngineSession();
  const [value] = useState<UnitsContextValue>(() => {
    const store = createStore<DrawingUnitsState>()(() => DEFAULT_UNITS);
    return {
      store,
      refresh: async () => {
        const units = await readUnits(session);
        if (units === null) return;
        const now = store.getState();
        if (now.lengthType !== units.lengthType || now.precision !== units.precision) store.setState(units);
      },
    };
  });
  const { refresh } = value;

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let last = "";
    const schedule = () => {
      const state = session.store.getState();
      const doc = activeDocument(state);
      const key = doc === null ? "" : `${doc.uid}:${doc.revision}`;
      if (key === last || state.status !== "ready") return;
      last = key;
      if (doc === null) {
        value.store.setState(DEFAULT_UNITS);
        return;
      }
      clearTimeout(timer);
      timer = setTimeout(() => void refresh(), REFRESH_DELAY_MS);
    };
    schedule();
    const unsubscribe = session.store.subscribe(schedule);
    return () => {
      unsubscribe();
      clearTimeout(timer);
    };
  }, [session, refresh, value.store]);

  return <UnitsContext value={value}>{children}</UnitsContext>;
}

/** The drawing's length type and precision; the defaults outside a workbench. */
export function useDrawingUnits(): DrawingUnitsState {
  const value = useContext(UnitsContext);
  return useStore(value?.store ?? OUTSIDE_WORKBENCH);
}

/** Reads the drawing's units again now. */
export function useRefreshDrawingUnits(): () => Promise<void> {
  const value = useContext(UnitsContext);
  return value?.refresh ?? (async () => undefined);
}
