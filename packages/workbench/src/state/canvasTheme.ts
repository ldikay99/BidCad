import type { CanvasTheme } from "@bidcad/engine-client";
import { type ColorTokenName, cssVar } from "@bidcad/ui-kit";
import { type RefObject, useEffect } from "react";
import { useEngineSession, useEngineState } from "../engine/index.ts";
import { useEffectiveTheme } from "./theme.ts";

/** Which design token feeds each colour the canvas draws with. */
const FIELDS = {
  background: "canvas",
  gridMinor: "grid-minor",
  gridMajor: "grid-major",
  axisX: "axis-x",
  axisY: "axis-y",
  selection: "selection",
  hover: "hover",
  grip: "grip",
  gripHot: "grip-hot",
  snap: "snap",
  crosshair: "crosshair",
} as const satisfies Record<keyof CanvasTheme, ColorTokenName>;

/** The canvas colours as the design tokens define them for `element` (the scope's theme in force). */
export function readCanvasTheme(element: Element): CanvasTheme {
  const style = getComputedStyle(element);
  const read = (token: ColorTokenName) => style.getPropertyValue(cssVar(token)).trim();
  const theme = {} as Record<keyof CanvasTheme, string>;
  for (const field of Object.keys(FIELDS) as Array<keyof CanvasTheme>) theme[field] = read(FIELDS[field]);
  return theme;
}

/**
 * Keeps the canvas colours (background, grid, axes, crosshair, selection, grips, snap markers) in step
 * with the theme in force: sent when the engine comes up (also after a restart) and whenever the theme
 * changes. `ref` is any element inside the scope, whose computed `--bc-*` values are the truth.
 */
export function useCanvasThemeSync(ref: RefObject<Element | null>): void {
  const session = useEngineSession();
  const theme = useEffectiveTheme();
  const status = useEngineState((s) => s.status);
  const epoch = useEngineState((s) => s.canvasEpoch);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `theme` and `epoch` are the triggers; the colours are read from the DOM.
  useEffect(() => {
    const element = ref.current;
    if (element === null || status !== "ready") return;
    void session.setCanvasTheme(readCanvasTheme(element));
  }, [session, ref, theme, status, epoch]);
}
