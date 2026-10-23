import type { CanvasTheme } from "@bidcad/engine-client";
import { type ColorTokenName, cssVar } from "@bidcad/ui-kit";
import { type RefObject, useEffect } from "react";
import { useEngineSession, useEngineState } from "../engine/index.ts";
import { useEffectiveTheme } from "./theme.ts";

/** The colours every theme must send. */
type RequiredField = {
  [K in keyof CanvasTheme]-?: undefined extends CanvasTheme[K] ? never : K;
}[keyof CanvasTheme];
type OptionalField = Exclude<keyof CanvasTheme, RequiredField>;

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
} as const satisfies Record<RequiredField, ColorTokenName>;

/**
 * Colours the renderer has its own defaults for (layout paper, selection-window outlines, a hovered
 * grip): sent when the theme defines the custom property, else the renderer keeps its default.
 */
const OPTIONAL_FIELDS = {
  paper: "--bc-paper",
  paperSurround: "--bc-paper-surround",
  windowStroke: "--bc-window-stroke",
  crossingStroke: "--bc-crossing-stroke",
  gripHover: "--bc-grip-hover",
} as const satisfies Record<OptionalField, `--bc-${string}`>;

/** The canvas colours as the design tokens define them for `element` (the scope's theme in force). */
export function readCanvasTheme(element: Element): CanvasTheme {
  const style = getComputedStyle(element);
  const read = (token: ColorTokenName) => style.getPropertyValue(cssVar(token)).trim();
  const required = {} as Record<RequiredField, string>;
  for (const field of Object.keys(FIELDS) as RequiredField[]) required[field] = read(FIELDS[field]);
  const theme: CanvasTheme = required;
  for (const field of Object.keys(OPTIONAL_FIELDS) as OptionalField[]) {
    const value = style.getPropertyValue(OPTIONAL_FIELDS[field]).trim();
    if (value !== "") theme[field] = value;
  }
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
