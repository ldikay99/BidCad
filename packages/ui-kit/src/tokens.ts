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
  "control-height",
  "control-height-lg",
  "icon-size",
  "icon-size-lg",
  "z-dock",
  "z-overlay",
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
