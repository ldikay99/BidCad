import { useEffect, useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { asArray, asObject, num, str } from "../../dialogs/common/json.ts";
import type { Animation } from "./animation.ts";

/** One channel over the whole animation, at equal times from its start to its end. */
export interface Curve {
  channel: string;
  min: number;
  max: number;
  values: readonly number[];
}

/** Values asked for: more than the pixels of a laptop's timeline would not be seen. */
const COUNT = 600;

/** The channels as the engine says they move; read again when the animation changes. */
export function useCurves(animation: Animation, channels: readonly string[]): readonly Curve[] {
  const session = useEngineSession();
  const [curves, setCurves] = useState<readonly Curve[]>([]);
  const asked = channels.join(" ");
  useEffect(() => {
    if (asked === "" || animation.seconds <= 0) {
      setCurves([]);
      return;
    }
    let live = true;
    session
      .runCommand("model3d.tour.curves", {
        tour: animation.handle,
        channels: asked.split(" "),
        count: COUNT,
      })
      .then(
        (v) => {
          if (!live) return;
          setCurves(
            asArray(asObject(v).channels).map((c) => {
              const o = asObject(c);
              return {
                channel: str(o.channel),
                min: num(o.min, 0),
                max: num(o.max, 0),
                values: asArray(o.values).map((n) => num(n, 0)),
              };
            }),
          );
        },
        () => live && setCurves([]),
      );
    return () => {
      live = false;
    };
  }, [session, animation, asked]);
  return curves;
}

/** The value of a curve at a moment. */
export function curveAt(c: Curve, time: number, seconds: number): number | null {
  if (c.values.length === 0 || seconds <= 0) return null;
  const at = Math.round((Math.min(time, seconds) / seconds) * (c.values.length - 1));
  return c.values[at] ?? null;
}

/** The line of a curve in a box `height` high, `perSecond` wide a second. */
export function curvePath(
  c: Curve,
  seconds: number,
  perSecond: number,
  height: number,
  room: number,
): string {
  const n = c.values.length;
  if (n < 2) return "";
  const span = c.max - c.min;
  const flat = span < 1e-6;
  const dx = (seconds * perSecond) / (n - 1);
  let d = "";
  for (let i = 0; i < n; i++) {
    const up = flat ? 0.5 : ((c.values[i] ?? 0) - c.min) / span;
    d += `${i === 0 ? "M" : "L"}${(i * dx).toFixed(1)} ${(height - room - up * (height - 2 * room)).toFixed(1)}`;
  }
  return d;
}
