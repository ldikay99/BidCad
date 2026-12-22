import type { JsonValue } from "@bidcad/engine-client";
import type { CanvasRect, Half3d, Split3dInfo } from "@bidcad/protocol";
import { type CSSProperties, type RefObject, useLayoutEffect } from "react";
import type { StoreApi } from "zustand/vanilla";
import { type EngineSession, type EngineState, useEngineState } from "../../engine/index.ts";
import { type SplitPrefs, UI_DEFAULTS, type UiState } from "../../state/ui.ts";
import { is3d } from "./actions.ts";

/* The plan and the 3D view side by side. The engine lays the halves out, sends pointers to the one they
 * are in and says which one is in use; here is what the interface asks about that. */

type View3dState = Pick<EngineState, "view3d" | "activeDoc">;

/** The halves on the canvas; `null` when one view has it to itself. */
export function shownSplit(s: View3dState): Split3dInfo | null {
  const split = s.activeDoc === null ? undefined : s.view3d?.split;
  return split?.shown === true ? split : null;
}

/** Both views were asked for, whether or not they fit or a sheet is in front of them now. */
export function wantsSplit(s: View3dState): boolean {
  return s.activeDoc !== null && s.view3d?.split !== undefined;
}

/** The keyboard and the view's own keys are for the 3D view: it is alone, or its half is in use. */
export function in3d(s: View3dState): boolean {
  return is3d(s) && (shownSplit(s)?.active ?? "model") === "model";
}

const inside = (r: CanvasRect, x: number, y: number) =>
  x >= r.x && y >= r.y && x < r.x + r.width && y < r.y + r.height;

/** The view under a point of the canvas, CSS pixels. */
export function halfAt(s: View3dState, x: number, y: number): Half3d {
  if (!is3d(s)) return "plan";
  const split = shownSplit(s);
  return split === null || inside(split.model, x, y) ? "model" : "plan";
}

/** The `view3d.split` command. */
export function showSplit(
  session: EngineSession,
  params: { on?: boolean; ratio?: number; swap?: boolean; active?: Half3d },
): Promise<void> {
  return session.executeCommand("view3d.split", params);
}

/** Where a half is, as a style for what lies over it; `undefined` when it has the whole canvas. */
export function useHalfBox(half: Half3d): CSSProperties | undefined {
  const box = useEngineState((s) => shownSplit(s)?.[half]);
  return (
    box && { left: box.x, top: box.y, width: box.width, height: box.height, right: "auto", bottom: "auto" }
  );
}

/**
 * Controls that go away with a view (F4 pressed on the divider, say) leave the keyboard to the canvas, or
 * the next key would go nowhere.
 */
export function useFocusBack(controls: RefObject<HTMLElement | null>): void {
  useLayoutEffect(() => {
    const el = controls.current;
    return () => {
      if (el?.contains(document.activeElement)) document.getElementById("bc-canvas")?.focus();
    };
  }, [controls]);
}

const same = (a: SplitPrefs, b: SplitPrefs) => a.ratio === b.ratio && a.swap === b.swap && a.open === b.open;

/**
 * Remembers the divider and the sides with the other preferences and gives them to every engine that
 * starts. An engine that starts again brings the drawings back, not how they were looked at: the 3D view,
 * alone or beside the plan, opens again after it, and both views do when the recovery journal of a page
 * that was closed is restored. Returns the function that stops.
 */
export function keepSplit(session: EngineSession, ui: StoreApi<UiState>): () => void {
  /** The engine that runs knows the preferences: what it says is what the person chose. */
  let told = false;
  let shown: "plan" | "model" | "both" = "plan";
  const send = (id: string, params: JsonValue) =>
    session.call("cmd.execute", { id, params }).then(
      () => undefined,
      () => undefined,
    );
  const start = async () => {
    const { ratio, swap } = ui.getState().split;
    const again = shown;
    const own = ratio !== UI_DEFAULTS.split.ratio || swap !== UI_DEFAULTS.split.swap;
    if (again === "both") await send("view3d.split", { ratio, swap, on: true });
    else if (own) await send("view3d.split", { ratio, swap });
    if (again === "model") await send("view3d", { on: true });
    told = session.store.getState().status === "ready";
  };
  let starting = false;
  const follow = (s: EngineState) => {
    if (s.status !== "ready") {
      told = false;
      starting = false;
      return;
    }
    if (!told) {
      if (!starting) {
        starting = true;
        void start();
      }
      return;
    }
    if (s.view3d === null || s.activeDoc === null) return;
    const split = s.view3d.split;
    shown = split !== undefined ? "both" : s.view3d.on ? "model" : "plan";
    const was = ui.getState().split;
    const next =
      split === undefined ? { ...was, open: false } : { ratio: split.ratio, swap: split.swap, open: true };
    if (!same(was, next)) ui.setState({ split: next });
  };
  const stop = session.store.subscribe(follow);
  follow(session.store.getState());
  session.onRestored = () => {
    if (ui.getState().split.open) void showSplit(session, { on: true });
  };
  return () => {
    stop();
    session.onRestored = null;
  };
}
