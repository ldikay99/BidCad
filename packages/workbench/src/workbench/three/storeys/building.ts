import type { JsonValue, StateDelta } from "@bidcad/engine-client";
import { useEffect } from "react";
import { useStore } from "zustand";
import { createStore, type StoreApi } from "zustand/vanilla";
import {
  type EngineSession,
  type EngineState,
  useEngineSession,
  useEngineState,
} from "../../../engine/index.ts";
import { errorText } from "../../dialogs/common/errors.ts";
import { asObject } from "../../dialogs/common/json.ts";
import { type Area, type Check, checkOf } from "./data.ts";

/*
 * What is wrong with the building of the drawing, shared by everything that shows it (the count on the
 * button, the palette, the notice before an export). It is asked of the engine again after a change of
 * the drawing while something shows it. The engine takes its time over a whole house and does one thing
 * at a time, so with only the count to keep up to date it waits for a longer pause.
 */

export type StoreysTab = "storeys" | "checks";

export interface BuildingState {
  /** The drawing `check` belongs to. */
  doc: number | null;
  /** `null` until the first answer. */
  check: Check | null;
  /** The drawing may have changed since `check` was answered. */
  stale: boolean;
  asking: boolean;
  error: string | null;
  /** The tab the palette opens with. */
  tab: StoreysTab;
  /** The storey the pointer is on: its area is outlined in the plan. */
  hover: Area | null;
}

interface Building {
  store: StoreApi<BuildingState>;
  watchers: number;
  /** Those of the watchers that show the findings themselves. */
  eager: number;
  timer: ReturnType<typeof setTimeout> | undefined;
  off: (() => void) | undefined;
  asked: number;
  changed: number;
  /** How long the last check took, in ms. */
  took: number;
}

const buildings = new WeakMap<EngineSession, Building>();

function of(session: EngineSession): Building {
  let building = buildings.get(session);
  if (building === undefined) {
    building = {
      store: createStore<BuildingState>()(() => ({
        doc: null,
        check: null,
        stale: false,
        asking: false,
        error: null,
        tab: "storeys",
        hover: null,
      })),
      watchers: 0,
      eager: 0,
      timer: undefined,
      off: undefined,
      asked: 0,
      changed: 0,
      took: 0,
    };
    buildings.set(session, building);
  }
  return building;
}

export function buildingOf(session: EngineSession): StoreApi<BuildingState> {
  return of(session).store;
}

/** The drawing may have a model: its objects are on layers of their own. */
export const hasModel = (s: EngineState) => s.layers.some((l) => l.name.toUpperCase().startsWith("3D-"));

/** A check the engine just gave (a build, a dismissal): it needs no asking. */
export function takeCheck(session: EngineSession, check: Check): void {
  const building = of(session);
  // An older question that is still on its way must not overwrite it.
  building.asked += 1;
  drop(building);
  building.store.setState({
    check,
    doc: session.store.getState().activeDoc,
    stale: false,
    asking: false,
    error: null,
  });
}

/** Forgets the question that was still to be asked. */
function drop(building: Building): void {
  clearTimeout(building.timer);
  building.timer = undefined;
}

/** Asks the engine what is wrong; resolves with `null` when it could not tell. */
export async function askCheck(session: EngineSession): Promise<Check | null> {
  const building = of(session);
  building.asked += 1;
  const mine = building.asked;
  const seen = building.changed;
  const doc = session.store.getState().activeDoc;
  drop(building);
  building.store.setState({ asking: true });
  const start = performance.now();
  try {
    const check = checkOf(await session.runCommand("model3d.check", {}));
    building.took = performance.now() - start;
    if (mine === building.asked) {
      const stale = seen !== building.changed;
      building.store.setState({ check, doc, stale, asking: false, error: null });
    }
    return check;
  } catch (e) {
    if (mine === building.asked) building.store.setState({ asking: false, error: errorText(e) });
    return null;
  }
}

/** Commands that only answer or move the view: what was read before still holds. */
export const ASKS =
  /^(model3d\.(storeys|check|status|scene|views|info|tour\.(list|check|path))|view3d(\..*)?|zoom(\..*)?|pan(\..*)?|regen|level|material\.list|selection\..*|getvar)$/i;

/** Changes settle this long before the building is looked at again. */
const PAUSE = 500;
/** With nothing but the count to show, the pause grows with what a check costs, up to this. */
const LONGEST = 20_000;

/** Whether the drawing may be another one after this: a command that changed it, another drawing. */
export function changes(d: StateDelta): boolean {
  if (d.docs !== undefined || d.activeDoc !== undefined) return true;
  return d.committed.some((c) => {
    if (c.kind !== "execute") return true;
    // A preview makes nothing.
    return !ASKS.test(c.id) && asObject(c.params).preview !== true;
  });
}

function pause(building: Building): number {
  return building.eager > 0 ? PAUSE : Math.min(LONGEST, Math.max(PAUSE, building.took * 10));
}

function later(session: EngineSession, building: Building, wait: number): void {
  drop(building);
  building.timer = setTimeout(() => {
    // A command that is running is not interrupted: it is looked at when it ended.
    if (session.store.getState().running !== null) later(session, building, PAUSE);
    else void askCheck(session);
  }, wait);
}

function watch(session: EngineSession, eager: boolean): () => void {
  const building = of(session);
  building.watchers += 1;
  if (eager) building.eager += 1;
  if (building.watchers === 1) {
    // Nobody looked: anything may have happened meanwhile.
    building.store.setState({ stale: true });
    later(session, building, 0);
    building.off = session.engine?.onDelta((d) => {
      if (d.activeDoc !== undefined && d.activeDoc !== building.store.getState().doc) {
        building.store.setState({ check: null, hover: null });
      }
      if (!changes(d)) return;
      building.changed += 1;
      building.store.setState({ stale: true });
      later(session, building, pause(building));
    });
  } else if (eager && building.timer !== undefined) {
    later(session, building, 0);
  }
  return () => {
    building.watchers -= 1;
    if (eager) building.eager -= 1;
    if (building.watchers > 0) return;
    drop(building);
    building.off?.();
    building.off = undefined;
  };
}

/**
 * The findings of the active drawing, kept up to date while the caller is shown; nothing is asked while
 * `when` is false. A caller that only counts them is not `eager`.
 */
export function useBuildingCheck(
  when: boolean,
  eager = true,
): {
  check: Check | null;
  stale: boolean;
  asking: boolean;
  error: string | null;
} {
  const session = useEngineSession();
  const store = buildingOf(session);
  const doc = useEngineState((s) => s.activeDoc);
  const active = when && doc !== null;
  useEffect(() => (active ? watch(session, eager) : undefined), [session, active, eager]);
  const state = useStore(store);
  const mine = state.doc === doc;
  return {
    check: active && mine ? state.check : null,
    stale: state.stale,
    asking: state.asking,
    error: state.error,
  };
}

/** The answer of a command that changes what is found (`model3d.check.dismiss` and `.restore`). */
export async function changeCheck(session: EngineSession, id: string, params: JsonValue): Promise<void> {
  takeCheck(session, checkOf(await session.runCommand(id, params)));
}
