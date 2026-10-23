import type { Modifiers } from "@bidcad/engine-client";
import { Button, usePortalContainer } from "@bidcad/ui-kit";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { modifiersOf } from "../../canvas/forwarder.ts";
import { errorText } from "./errors.ts";

/*
 * Picking for dialogs. A dialog that needs a point or objects from the drawing (the hatch boundary, the
 * insertion point of a block or a table) hides itself, shows a small bar and takes what the person picks
 * on the canvas, then comes back with it. The pick itself is the engine's: a point is where the engine's
 * cursor says a click would land (snapped, tracked, orthogonal), objects are the engine's selection.
 */

/** A point in drawing units. */
export type PickedPoint = readonly [number, number];

export type PickMode =
  /** One point; the pick ends with the click. */
  | "point"
  /** Any number of points, each checked by `validate`; Enter or Done ends the pick. */
  | "points"
  /** Objects chosen with the usual selection tools; Enter or Done takes the selection. */
  | "objects"
  /** Nothing to pick: the dialog is hidden to show the drawing (a preview); Enter accepts, Esc goes back. */
  | "confirm";

export interface PickRequest {
  mode: PickMode;
  /** What to do, already translated ("Pick an internal point"). */
  message: string;
  /** Text of the button that ends the pick (default "Done"). */
  doneLabel?: string;
  /** Text of the button that gives up (default "Cancel"). */
  cancelLabel?: string;
  /** `points` mode: asks the engine whether a point is acceptable; its refusal is shown and the point is dropped. */
  validate?: (point: PickedPoint) => Promise<void>;
}

export interface PickOutcome {
  points: readonly PickedPoint[];
  /** The selection when the pick ended (`objects` mode). */
  handles: readonly string[];
}

/** Where a click at a canvas pixel would land: the engine updates its cursor for that pixel, then says. */
export async function pointAtPixel(
  session: EngineSession,
  at: { x: number; y: number; modifiers: Modifiers; time: number },
): Promise<PickedPoint | null> {
  await session.call("input.pointer", {
    kind: "move",
    x: at.x,
    y: at.y,
    button: -1,
    buttons: 0,
    modifiers: at.modifiers,
    time: at.time,
  });
  const cursor = session.cursor.getState().cursor;
  return cursor === null ? null : [cursor.snapped.x, cursor.snapped.y];
}

/** Where a click on the canvas would land. */
export function pointAtClick(session: EngineSession, event: PointerEvent): Promise<PickedPoint | null> {
  return pointAtPixel(session, {
    x: event.offsetX,
    y: event.offsetY,
    modifiers: modifiersOf(event),
    time: event.timeStamp,
  });
}

interface ActivePick {
  request: PickRequest;
  points: readonly PickedPoint[];
  error: string | null;
  resolve: (outcome: PickOutcome | null) => void;
}

export interface UsePick {
  /** Starts a pick; resolves with what was picked, or `null` when it was cancelled. */
  start: (request: PickRequest) => Promise<PickOutcome | null>;
  /** The bar to render beside the dialog (nothing while no pick runs). */
  bar: ReactNode;
  /** A pick is running: the dialog is hidden. */
  picking: boolean;
}

/** The pick machinery of one dialog: call `start`, render `bar`, hide the dialog while `picking`. */
export function usePick(): UsePick {
  const session = useEngineSession();
  const [active, setActive] = useState<ActivePick | null>(null);
  // The pick in force, read by the listeners below (which outlive a render).
  const live = useRef<ActivePick | null>(null);

  const update = (next: ActivePick | null) => {
    live.current = next;
    setActive(next);
  };

  const finish = (outcome: PickOutcome | null) => {
    const current = live.current;
    if (current === null) return;
    update(null);
    current.resolve(outcome);
  };

  const done = () => {
    const current = live.current;
    if (current === null) return;
    finish({
      points: current.points,
      handles: current.request.mode === "objects" ? [...session.store.getState().selection] : [],
    });
  };

  const start = (request: PickRequest) =>
    new Promise<PickOutcome | null>((resolve) => {
      live.current?.resolve(null);
      update({ request, points: [], error: null, resolve });
    });

  const addPoint = async (current: ActivePick, point: PickedPoint) => {
    try {
      await current.request.validate?.(point);
      if (live.current === current) update({ ...current, points: [...current.points, point], error: null });
    } catch (error) {
      if (live.current === current) update({ ...current, error: errorText(error) });
    }
  };

  // A dialog that goes away while picking ends the pick.
  useEffect(() => () => live.current?.resolve(null), []);

  const mode = active?.request.mode;
  // The canvas clicks of a point pick are the pick's: the engine does not see them as selection clicks.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the handlers only read `live`.
  useEffect(() => {
    if (mode !== "point" && mode !== "points") return;
    const own = (e: Event): e is PointerEvent =>
      e instanceof PointerEvent && e.target instanceof HTMLCanvasElement && e.isPrimary && e.button === 0;
    const onDown = (e: Event) => {
      if (!own(e)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      void (async () => {
        const point = await pointAtClick(session, e).catch(() => null);
        const current = live.current;
        if (point === null || current === null) return;
        if (current.request.mode === "point") finish({ points: [point], handles: [] });
        else await addPoint(current, point);
      })();
    };
    const onUp = (e: Event) => {
      if (!own(e)) return;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    window.addEventListener("pointerdown", onDown, true);
    window.addEventListener("pointerup", onUp, true);
    return () => {
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("pointerup", onUp, true);
    };
  }, [mode, session]);

  // Enter ends a pick that takes several things, Esc cancels it; neither reaches the command line.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the handler only reads `live`.
  useEffect(() => {
    if (mode === undefined) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" && !(e.key === "Enter" && mode !== "point")) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") finish(null);
      else done();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [mode]);

  return {
    start,
    picking: active !== null,
    bar: active === null ? null : <PickBar active={active} onDone={done} onCancel={() => finish(null)} />,
  };
}

function PickBar({
  active,
  onDone,
  onCancel,
}: {
  active: ActivePick;
  onDone: () => void;
  onCancel: () => void;
}) {
  const { t, tp } = useI18n();
  const container = usePortalContainer();
  const { request, points, error } = active;
  const bar = (
    <section
      aria-label={t("Pick in the drawing")}
      className="fixed top-12 left-1/2 z-(--bc-z-dialog) flex max-w-[calc(100vw-32px)] -translate-x-1/2 flex-wrap items-center gap-3 rounded-lg border border-field-border bg-panel px-4 py-2 text-ui text-text shadow-2xl"
    >
      <div className="min-w-0">
        <p role="status" className="font-medium">
          {request.message}
        </p>
        {request.mode === "points" ? (
          <p className="text-text-dim">{tp("{n} point picked|{n} points picked", points.length)}</p>
        ) : null}
        {error === null ? null : (
          <p role="alert" className="text-danger">
            {error}
          </p>
        )}
      </div>
      {request.mode === "point" ? null : (
        <Button
          variant="primary"
          disabled={request.mode === "points" && points.length === 0}
          onClick={onDone}
        >
          {request.doneLabel ?? t("Done")}
        </Button>
      )}
      <Button onClick={onCancel}>{request.cancelLabel ?? t("Cancel")}</Button>
    </section>
  );
  return createPortal(bar, container ?? document.body);
}
