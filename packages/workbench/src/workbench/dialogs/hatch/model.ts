import type { ColorInfo, JsonValue } from "@bidcad/engine-client";
import { asArray, asObject, bool, type JsonObject, num, str } from "../common/json.ts";
import { colorParam, hexFromRgb } from "../pickers/colors.ts";

/** How the area is filled. */
export type FillType = "pattern" | "gradient";

/** The gradient shapes the engine draws (the `INV…` forms are these with the colours swapped). */
export const GRADIENT_SHAPES = ["LINEAR", "CYLINDER", "CURVED", "SPHERICAL", "HEMISPHERICAL"] as const;
export type GradientShape = (typeof GRADIENT_SHAPES)[number];

/** What to do with islands inside the outer boundary (`style` of the hatch commands). */
export type IslandStyle = "normal" | "outer" | "ignore";
export const ISLAND_STYLES: readonly IslandStyle[] = ["normal", "outer", "ignore"];

/** Where the pattern starts (`originMode`). */
export type OriginMode = "current" | "bottomLeft" | "bottomRight" | "topLeft" | "topRight" | "center";
export const ORIGIN_MODES: readonly OriginMode[] = [
  "current",
  "bottomLeft",
  "bottomRight",
  "topLeft",
  "topRight",
  "center",
];

/** Where the new hatch goes in the draw order. */
export type DrawOrder = "back" | "front";

/** Everything the dialog edits. */
export interface HatchSettings {
  fill: FillType;
  pattern: string;
  scale: number;
  /** Degrees. */
  angle: number;
  gradientShape: GradientShape;
  gradientInverted: boolean;
  color1: ColorInfo;
  color2: ColorInfo;
  /** Degrees. */
  gradientAngle: number;
  centered: boolean;
  associative: boolean;
  separate: boolean;
  island: IslandStyle;
  originMode: OriginMode;
  drawOrder: DrawOrder;
}

export const DEFAULT_SETTINGS: HatchSettings = {
  fill: "pattern",
  pattern: "ANSI31",
  scale: 1,
  angle: 0,
  gradientShape: "LINEAR",
  gradientInverted: false,
  color1: { kind: "index", value: 5 },
  color2: { kind: "index", value: 7 },
  gradientAngle: 0,
  centered: true,
  associative: true,
  separate: false,
  island: "normal",
  originMode: "current",
  drawOrder: "back",
};

/** The settings the drawing remembers (`HPNAME`, `HPSCALE`, `HPANG` by `getvar`; angles come in degrees). */
export function settingsFromVars(vars: Readonly<Record<string, JsonValue | undefined>>): HatchSettings {
  const scale = num(vars.HPSCALE, DEFAULT_SETTINGS.scale);
  return {
    ...DEFAULT_SETTINGS,
    pattern: str(vars.HPNAME, DEFAULT_SETTINGS.pattern).toUpperCase() || DEFAULT_SETTINGS.pattern,
    scale: scale > 0 ? scale : DEFAULT_SETTINGS.scale,
    angle: num(vars.HPANG, DEFAULT_SETTINGS.angle),
  };
}

/** Two-colour presets of the Gradient tab (an index or a true colour each). */
export interface GradientPreset {
  id: "blueWhite" | "redYellow" | "greenCyan" | "grayRamp" | "magentaWhite";
  color1: ColorInfo;
  color2: ColorInfo;
}

export const GRADIENT_PRESETS: readonly GradientPreset[] = [
  { id: "blueWhite", color1: { kind: "index", value: 5 }, color2: { kind: "index", value: 7 } },
  { id: "redYellow", color1: { kind: "index", value: 1 }, color2: { kind: "index", value: 2 } },
  { id: "greenCyan", color1: { kind: "index", value: 3 }, color2: { kind: "index", value: 4 } },
  { id: "magentaWhite", color1: { kind: "index", value: 6 }, color2: { kind: "index", value: 7 } },
  { id: "grayRamp", color1: { kind: "rgb", value: "#404040" }, color2: { kind: "rgb", value: "#d8d8d8" } },
];

/** The boundary: internal points and closed objects. */
export interface Boundary {
  points: readonly (readonly [number, number])[];
  handles: readonly string[];
}

/** The gradient's engine name: the shape, with `INV` in front when the colours are swapped. */
export function gradientName(shape: GradientShape, inverted: boolean): string {
  return inverted ? `INV${shape}` : shape;
}

function boundaryParams(boundary: Boundary): JsonObject {
  const out: JsonObject = {};
  if (boundary.points.length > 0) out.points = boundary.points.map(([x, y]) => [x, y]);
  if (boundary.handles.length > 0) out.handles = [...boundary.handles];
  return out;
}

/** A gradient colour as the commands read it: text (`"3"`, `"#rrggbb"`, `"ByLayer"`), never a bare number. */
export function gradientColor(color: ColorInfo): string {
  return String(colorParam(color));
}

/** The command a settings value creates: `hatch` for a pattern or solid fill, `gradient` for a gradient. */
export function createCommand(settings: HatchSettings): "hatch" | "gradient" {
  return settings.fill === "gradient" ? "gradient" : "hatch";
}

/** The JSON form of HATCH or GRADIENT for the dialog's settings and boundary. */
export function createParams(settings: HatchSettings, boundary: Boundary): JsonObject {
  const params: JsonObject = {
    ...boundaryParams(boundary),
    associative: settings.associative,
    separate: settings.separate,
    style: settings.island,
    originMode: settings.originMode,
  };
  if (settings.fill === "gradient") {
    params.name = gradientName(settings.gradientShape, settings.gradientInverted);
    params.color1 = gradientColor(settings.color1);
    params.color2 = gradientColor(settings.color2);
    params.angle = settings.gradientAngle;
    params.centered = settings.centered;
  } else {
    params.pattern = settings.pattern;
    params.scale = settings.scale;
    params.angle = settings.angle;
  }
  return params;
}

/** What an existing hatch shows in the dialog (`properties` of a hatch). */
export interface HatchInfo {
  handle: string;
  pattern: string;
  solid: boolean;
  scale: number;
  /** Degrees. */
  angle: number;
  associative: boolean;
  island: IslandStyle;
  gradient: {
    shape: GradientShape;
    inverted: boolean;
    color1: ColorInfo;
    color2: ColorInfo;
    angle: number;
    centered: boolean;
  } | null;
}

function colorFromEngine(value: JsonValue | undefined, fallback: ColorInfo): ColorInfo {
  const o = asObject(value);
  const v = o.value;
  switch (o.kind) {
    case "index":
      return typeof v === "number" ? { kind: "index", value: v } : fallback;
    case "true": {
      const [r, g, b] = asArray(v);
      return typeof r === "number" && typeof g === "number" && typeof b === "number"
        ? { kind: "rgb", value: hexFromRgb(r, g, b) }
        : fallback;
    }
    case "rgb":
      return typeof v === "string" ? { kind: "rgb", value: v } : fallback;
    case "byBlock":
      return { kind: "byBlock" };
    case "byLayer":
      return { kind: "byLayer" };
    default:
      return fallback;
  }
}

function gradientFromEngine(value: JsonValue | undefined): HatchInfo["gradient"] {
  const g = asObject(value);
  if (typeof g.name !== "string") return null;
  const name = g.name.toUpperCase();
  const inverted = name.startsWith("INV");
  const base = inverted ? name.slice(3) : name;
  const shape = GRADIENT_SHAPES.find((s) => s === base) ?? "LINEAR";
  return {
    shape,
    inverted,
    color1: colorFromEngine(g.color1, DEFAULT_SETTINGS.color1),
    color2: colorFromEngine(g.color2, DEFAULT_SETTINGS.color2),
    angle: (num(g.angle, 0) * 180) / Math.PI,
    centered: bool(g.centered, true),
  };
}

/** The hatches in a `properties` answer (anything else is skipped). */
export function hatchesFromProperties(answer: JsonValue): HatchInfo[] {
  const out: HatchInfo[] = [];
  for (const raw of asArray(asObject(answer).objects)) {
    const o = asObject(raw);
    if (o.type !== "Hatch" || typeof o.handle !== "string") continue;
    const g = asObject(o.geometry);
    const style = num(g.style, 0);
    out.push({
      handle: o.handle,
      pattern: str(g.pattern, "SOLID"),
      solid: bool(g.solid),
      scale: num(g.scale, 1),
      angle: (num(g.angle, 0) * 180) / Math.PI,
      associative: bool(g.associative),
      island: style === 1 ? "outer" : style === 2 ? "ignore" : "normal",
      gradient: gradientFromEngine(g.gradient),
    });
  }
  return out;
}

/** The dialog's settings for hatches being edited (the first one's values; the others follow). */
export function settingsFromHatch(info: HatchInfo, base: HatchSettings): HatchSettings {
  const gradient = info.gradient;
  return {
    ...base,
    fill: gradient === null ? "pattern" : "gradient",
    pattern: info.solid && gradient !== null ? base.pattern : info.pattern,
    scale: info.scale > 0 ? info.scale : base.scale,
    angle: info.angle,
    associative: info.associative,
    island: info.island,
    ...(gradient === null
      ? {}
      : {
          gradientShape: gradient.shape,
          gradientInverted: gradient.inverted,
          color1: gradient.color1,
          color2: gradient.color2,
          gradientAngle: gradient.angle,
          centered: gradient.centered,
        }),
  };
}

/**
 * The JSON form of HATCHEDIT for what the person changed in the settings of the hatches `handles`
 * (`null` when nothing differs from `before`, so OK does not send a command).
 */
export function editParams(
  settings: HatchSettings,
  before: HatchSettings,
  handles: readonly string[],
): JsonObject | null {
  const params: JsonObject = { handles: [...handles] };
  let changed = false;
  const set = (key: string, value: JsonValue) => {
    params[key] = value;
    changed = true;
  };
  if (settings.fill === "gradient") {
    const gradient = {
      name: gradientName(settings.gradientShape, settings.gradientInverted),
      color1: gradientColor(settings.color1),
      color2: gradientColor(settings.color2),
      angle: settings.gradientAngle,
      centered: settings.centered,
    };
    const was = before.fill === "gradient";
    const same =
      was &&
      gradient.name === gradientName(before.gradientShape, before.gradientInverted) &&
      gradient.color1 === gradientColor(before.color1) &&
      gradient.color2 === gradientColor(before.color2) &&
      gradient.angle === before.gradientAngle &&
      gradient.centered === before.centered;
    if (!same) set("gradient", gradient);
  } else {
    if (settings.fill !== before.fill || settings.pattern !== before.pattern)
      set("pattern", settings.pattern);
    if (settings.scale !== before.scale) set("scale", settings.scale);
    if (settings.angle !== before.angle) set("angle", settings.angle);
  }
  if (settings.associative !== before.associative) set("associative", settings.associative);
  if (settings.island !== before.island) set("style", settings.island);
  if (settings.originMode !== "current") set("originMode", settings.originMode);
  return changed ? params : null;
}

/** One pattern of the picker. */
export interface PatternLineFamily {
  /** Degrees. */
  angle: number;
  origin: readonly [number, number];
  /** Shift along the line and spacing between lines, before the angle turns them. */
  delta: readonly [number, number];
  /** Dash lengths: positive draws, negative skips; none: continuous. */
  dashes: readonly number[];
}

export interface PatternEntry {
  name: string;
  description: string;
  /** The line families when the engine reports them (`undefined`: no preview available). */
  lines: readonly PatternLineFamily[] | undefined;
  user: boolean;
}

function pairOf(value: JsonValue | undefined): readonly [number, number] | null {
  const [a, b] = asArray(value);
  return typeof a === "number" && typeof b === "number" ? [a, b] : null;
}

function familiesOf(value: JsonValue | undefined): readonly PatternLineFamily[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const out: PatternLineFamily[] = [];
  for (const raw of value) {
    const f = asObject(raw);
    const origin = pairOf(f.origin);
    const delta = pairOf(f.delta);
    if (origin === null || delta === null) continue;
    out.push({
      angle: num(f.angle, 0),
      origin,
      delta,
      dashes: asArray(f.dashes).filter((d): d is number => typeof d === "number" && Number.isFinite(d)),
    });
  }
  return out;
}

/**
 * The patterns of `hatch.patterns`: the built-in ones (names, or objects with a description and line
 * families when the engine gives them) and those loaded from pattern files.
 */
export function patternsFromEngine(answer: JsonValue): PatternEntry[] {
  const o = asObject(answer);
  const entries: PatternEntry[] = [];
  const seen = new Set<string>();
  const add = (raw: JsonValue, user: boolean) => {
    const e = typeof raw === "string" ? { name: raw } : asObject(raw);
    const name = str(e.name).toUpperCase();
    if (name === "" || seen.has(name)) return;
    seen.add(name);
    entries.push({
      name,
      description: str(e.description),
      lines: name === "SOLID" ? [] : familiesOf(e.lines),
      user,
    });
  };
  for (const p of asArray(o.standard)) add(p, false);
  for (const p of asArray(o.user)) add(p, true);
  if (!seen.has("SOLID")) entries.unshift({ name: "SOLID", description: "", lines: [], user: false });
  return entries;
}

/** Lines of one swatch, in pattern units inside a square of side `size`. */
export interface SwatchLine {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  dashes: readonly number[];
}

/** Most lines drawn per family: a swatch is a hint of the pattern, not the pattern. */
const MAX_LINES_PER_FAMILY = 48;

/**
 * The lines of a swatch of the pattern: each family's parallel lines through a square of side `size`
 * (in pattern units), long enough to cross it. A family is a line at `angle` through `origin`, repeated
 * by `delta` (a shift along the line and a spacing across it). Pure drawing of the engine's definition.
 */
export function swatchLines(families: readonly PatternLineFamily[], size: number): SwatchLine[] {
  const lines: SwatchLine[] = [];
  const centre = size / 2;
  for (const f of families) {
    const a = (f.angle * Math.PI) / 180;
    const cos = Math.cos(a);
    const sin = Math.sin(a);
    const across = f.delta[1];
    if (!Number.isFinite(across) || Math.abs(across) < 1e-9 || !Number.isFinite(size) || size <= 0) continue;
    // Line k lies at offset `first + k * across` along the normal (-sin, cos); the square spans [low, high].
    const first = -f.origin[0] * sin + f.origin[1] * cos;
    const corners = [0, -size * sin, size * cos, size * (cos - sin)];
    const low = Math.min(...corners);
    const high = Math.max(...corners);
    const k1 = (low - first) / across;
    const k2 = (high - first) / across;
    const from = Math.ceil(Math.min(k1, k2) - 1e-9);
    const to = Math.floor(Math.max(k1, k2) + 1e-9);
    const stride = Math.max(1, Math.ceil((to - from + 1) / MAX_LINES_PER_FAMILY));
    const along = centre * cos + centre * sin;
    for (let k = from; k <= to; k += stride) {
      const offset = first + k * across;
      const qx = -sin * offset + cos * along;
      const qy = cos * offset + sin * along;
      lines.push({
        x1: qx - cos * size,
        y1: qy - sin * size,
        x2: qx + cos * size,
        y2: qy + sin * size,
        dashes: f.dashes,
      });
    }
  }
  return lines;
}

/** The side of the square a swatch shows: about eight of the widest spacing, so the pattern reads. */
export function swatchSize(families: readonly PatternLineFamily[]): number {
  let widest = 0;
  for (const f of families) {
    const spacing = Math.hypot(f.delta[0], f.delta[1]);
    if (Number.isFinite(spacing) && spacing > widest) widest = spacing;
  }
  return widest > 0 ? widest * 8 : 1;
}
