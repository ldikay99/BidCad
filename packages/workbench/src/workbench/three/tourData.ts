import type { JsonValue, StateDelta, Tour3dParams, Tour3dStatus } from "@bidcad/engine-client";
import { useCallback, useEffect, useState } from "react";
import { type EngineSession, pushHistory, useEngineSession } from "../../engine/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { asArray, asObject, num, str } from "../dialogs/common/json.ts";

/* The camera tours of the drawing, as the engine tells them, and what the palette asks of it. */

export interface TourStop {
  /** Its number, from 1. */
  stop: number;
  /** To the next stop, and standing still here first. */
  seconds: number;
  pause: number;
  lens: number;
  /** When the tour gets here, seconds from its start. */
  arrival: number;
}

export interface Tour {
  handle: string;
  name: string;
  closed: boolean;
  seconds: number;
  stops: readonly TourStop[];
}

/** Something in the way of a tour. */
export interface TourFinding {
  message: string;
  /** When it happens, if it is known. */
  seconds: number | null;
  /** The number of the stop where the stretch begins. */
  stop: number;
  fix: { command: string; params: JsonValue } | null;
}

export function toursOf(value: JsonValue | undefined): readonly Tour[] {
  return asArray(asObject(value).tours).map((v) => {
    const t = asObject(v);
    const arrivals = asArray(t.arrivals);
    return {
      handle: str(t.handle),
      name: str(t.name),
      closed: t.closed === true,
      seconds: num(t.seconds, 0),
      stops: asArray(t.stops).map((s, i) => {
        const stop = asObject(s);
        return {
          stop: num(stop.stop, i + 1),
          seconds: num(stop.seconds, 0),
          pause: num(stop.pause, 0),
          lens: num(stop.lens, 0),
          arrival: num(arrivals[i], 0),
        };
      }),
    };
  });
}

export function findingsOf(value: JsonValue | undefined): readonly TourFinding[] {
  return asArray(asObject(value).findings).map((v) => {
    const f = asObject(v);
    const fix = asObject(f.fix);
    return {
      message: str(f.message),
      seconds: typeof f.seconds === "number" ? f.seconds : null,
      stop: num(asArray(f.stretch)[0], 1),
      fix: typeof fix.command === "string" ? { command: fix.command, params: fix.params ?? {} } : null,
    };
  });
}

/** Commands that only answer: a list read after them would be the same. */
const ASKS =
  /^(model3d\.(tour\.(list|check|path|keys|curves)|scene|views|info)|view3d(\..*)?|level|material\.list)$/i;

/** A command after which the tours may be others (undo too). */
export function changesTours(c: StateDelta["committed"][number]): boolean {
  return c.kind !== "execute" || !ASKS.test(c.id);
}

/**
 * The tours of the drawing, read again after every command that may have changed them (undo too).
 * `null` while they are read for the first time.
 */
export function useTours(): { tours: readonly Tour[] | null; error: string | null } {
  const session = useEngineSession();
  const [tours, setTours] = useState<readonly Tour[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    let asked = 0;
    const read = () => {
      const mine = ++asked;
      session.runCommand("model3d.tour.list", {}).then(
        (v) => {
          if (!live || mine !== asked) return;
          setTours(toursOf(v));
          setError(null);
        },
        (e: unknown) => live && mine === asked && setError(errorText(e)),
      );
    };
    read();
    const off = session.engine?.onDelta((d) => {
      const other = d.docs !== undefined || d.activeDoc !== undefined;
      if (other || d.committed.some(changesTours)) read();
    });
    return () => {
      live = false;
      off?.();
    };
  }, [session]);
  return { tours, error };
}

/** The tour the interface is about: the one asked for, else the newest. */
export function tourShown(tours: readonly Tour[], handle: string | null): Tour | null {
  return tours.find((x) => x.handle === handle) ?? tours.at(-1) ?? null;
}

/** One `view3d.tour` request; `null` (and the reason in the command history) when it is refused. */
export async function askTour(session: EngineSession, params: Tour3dParams): Promise<Tour3dStatus | null> {
  const engine = session.engine;
  if (engine === null) return null;
  try {
    return (await engine.ext("view3d.tour", params)).value;
  } catch (e) {
    pushHistory(session.store, [{ text: errorText(e), kind: "error" }]);
    return null;
  }
}

/** Runs one command after the other for the palette: whether one runs, and why the last one failed. */
export function useAction() {
  const session = useEngineSession();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const run = useCallback(
    async (id: string, params: JsonValue): Promise<JsonValue | null> => {
      setBusy(true);
      setError(null);
      try {
        return await session.runCommand(id, params);
      } catch (e) {
        setError(errorText(e));
        return null;
      } finally {
        setBusy(false);
      }
    },
    [session],
  );
  return { run, busy, error };
}

/** Making one takes longer than using it, and a drag writes many moments. */
const SECONDS = new Map<string, Intl.NumberFormat>();

/** Seconds as "1:05.2". */
export function momentText(seconds: number, locale: string): string {
  const tenths = Math.max(0, Math.round(seconds * 10));
  let format = SECONDS.get(locale);
  if (format === undefined) {
    format = new Intl.NumberFormat(locale, {
      minimumIntegerDigits: 2,
      minimumFractionDigits: 1,
      maximumFractionDigits: 1,
    });
    SECONDS.set(locale, format);
  }
  const rest = format.format((tenths % 600) / 10);
  return `${Math.floor(tenths / 600)}:${rest}`;
}

/** The stop a moment belongs to: the last one reached. */
export function stopAt(tour: Tour, seconds: number): number {
  let at = tour.stops[0]?.stop ?? 1;
  for (const s of tour.stops) if (s.arrival <= seconds + 0.02) at = s.stop;
  return at;
}
