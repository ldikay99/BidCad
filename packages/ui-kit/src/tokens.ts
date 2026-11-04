/** Colour tokens: defined by every theme with the same set of names (`--bc-<name>`). */
export const COLOR_TOKENS = [
  "chrome",
  "chrome-alt",
  "panel",
  "panel-border",
  "control",
  "control-hover",
  "control-active",
  "field",
  "field-border",
  "text",
  "text-dim",
  "text-faint",
  "text-on-accent",
  "accent",
  "accent-hover",
  "focus-ring",
  "selection",
  "hover",
  "warn",
  "danger",
  "success",
  "overlay",
  "canvas",
  "grid-minor",
  "grid-major",
  "axis-x",
  "axis-y",
  "crosshair",
  "grip",
  "grip-hot",
  "snap",
  "cmd-bg",
  "cmd-text",
  "cmd-prompt",
  "cmd-keyword",
  "cmd-border",
  "scrollbar-track",
  "scrollbar-thumb",
  "scrollbar-thumb-hover",
] as const;

/** Tokens the canvas renderer reads (sent to the engine on theme change). */
export const CANVAS_TOKENS = [
  "canvas",
  "grid-minor",
  "grid-major",
  "axis-x",
  "axis-y",
  "crosshair",
  "selection",
  "hover",
  "grip",
  "grip-hot",
  "snap",
] as const satisfies readonly ColorTokenName[];

/** Tokens that do not change with the theme: spacing, radius, typography, sizes and layers. */
export const SCALE_TOKENS = [
  "space-1",
  "space-2",
  "space-3",
  "space-4",
  "space-5",
  "space-6",
  "radius-sm",
  "radius",
  "radius-lg",
  "font-ui",
  "font-mono",
  "font-size-xs",
  "font-size-ui",
  "font-size-lg",
  "font-size-title",
  "line-height-ui",
  "ui-scale",
  "control-height",
  "control-height-lg",
  "bar-height",
  "check-size",
  "icon-size",
  "icon-size-lg",
  "scrollbar-size",
  "touch-target",
  "rail-width",
  "drawer-width-sm",
  "drawer-width",
  "drawer-width-lg",
  "bottom-bar-height",
  "safe-top",
  "safe-right",
  "safe-bottom",
  "safe-left",
  "keyboard-inset",
  "motion",
  "bp-s",
  "bp-m",
  "bp-l",
  "bp-xl",
  "bp-large",
  "bp-short",
  "z-dock",
  "z-overlay",
  "z-drawer",
  "z-menu",
  "z-dialog",
  "z-tooltip",
] as const;

export type ColorTokenName = (typeof COLOR_TOKENS)[number];
export type ScaleTokenName = (typeof SCALE_TOKENS)[number];

/** The CSS custom property name of a token, e.g. `cssVar("accent")` is `"--bc-accent"`. */
export function cssVar(name: ColorTokenName | ScaleTokenName): `--bc-${string}` {
  return `--bc-${name}`;
}

/**
 * Responsive breakpoints in CSS pixels (docs/design/responsive.md). Widths are viewport widths; a class
 * starts at its value: XS below `s`, S from `s`, M from `m`, L from `l`, XL from `xl`.
 */
export const BREAKPOINTS = {
  s: 480,
  m: 768,
  l: 1100,
  xl: 1440,
  /** Large displays: the optional UI scale applies from here. */
  large: 1920,
  /** Short viewports: height below this value (a phone held sideways, on-screen keyboard up). */
  short: 480,
} as const;

/** Width classes, narrowest first. */
export const WIDTH_CLASSES = ["xs", "s", "m", "l", "xl"] as const;
export type WidthClass = (typeof WIDTH_CLASSES)[number];

/** The width class of a viewport width in CSS pixels. Non-finite or negative widths are XS. */
export function widthClassFor(width: number): WidthClass {
  if (!(width >= BREAKPOINTS.s)) return "xs";
  if (width < BREAKPOINTS.m) return "s";
  if (width < BREAKPOINTS.l) return "m";
  if (width < BREAKPOINTS.xl) return "l";
  return "xl";
}

/** True when `width` is `min` or wider, for example `isAtLeast("l", "m")`. */
export function isAtLeast(width: WidthClass, min: WidthClass): boolean {
  return WIDTH_CLASSES.indexOf(width) >= WIDTH_CLASSES.indexOf(min);
}

/** The media queries behind `useBreakpoint` (the same text the stylesheets use). */
export const MEDIA_QUERIES = {
  s: `(min-width: ${BREAKPOINTS.s}px)`,
  m: `(min-width: ${BREAKPOINTS.m}px)`,
  l: `(min-width: ${BREAKPOINTS.l}px)`,
  xl: `(min-width: ${BREAKPOINTS.xl}px)`,
  large: `(min-width: ${BREAKPOINTS.large}px)`,
  short: `(max-height: ${BREAKPOINTS.short - 1}px)`,
  coarse: "(pointer: coarse)",
} as const;

/** The minimum touch target in CSS pixels under a coarse pointer (`--bc-touch-target`). */
export const TOUCH_TARGET_PX = 44;
