import type { JsonValue } from "@bidcad/engine-client";
import type { I18n } from "@bidcad/i18n";
import { asArray, asObject, num, str } from "../../dialogs/common/json.ts";

/* What is done with the light of finished pictures (`render.grade`), as the palette shows it. */

/** Only what is set; empty: the picture as the renderer made it. */
export type Grade = Readonly<Record<string, JsonValue>>;

type Translate = I18n["t"];

export interface Adjustment {
  key: string;
  min: number;
  max: number;
  step: number;
}

const both = (key: string): Adjustment => ({ key, min: -100, max: 100, step: 1 });
const amount = (key: string): Adjustment => ({ key, min: 0, max: 100, step: 1 });

export const LIGHT = [
  { key: "exposure", min: -5, max: 5, step: 0.05 },
  ...["contrast", "highlights", "shadows", "whites", "blacks"].map(both),
];
export const COLOUR = ["temperature", "tint", "saturation", "vibrance"].map(both);
export const FINISH = [
  amount("sharpness"),
  amount("glow"),
  both("vignette"),
  amount("grain"),
  amount("softness"),
];
export const SHADOWS = amount("shadowsAmount");
export const LIGHTS = amount("lightsAmount");
/** The colours that dark and bright parts take until another is chosen (as the engine has them). */
export const DEFAULT_COLOURS = { shadowsColor: "#33739e", lightsColor: "#ffb866" } as const;

export function adjustmentName(t: Translate, key: string): string {
  const names: Record<string, string> = {
    exposure: t("Exposure"),
    contrast: t("Contrast"),
    highlights: t("Bright parts"),
    shadows: t("Dark parts"),
    whites: t("Whites"),
    blacks: t("Blacks"),
    temperature: t("Warmth"),
    tint: t("Tint"),
    saturation: t("Saturation"),
    vibrance: t("Vibrance"),
    sharpness: t("Sharpness"),
    glow: t("Glow"),
    vignette: t("Dark corners"),
    grain: t("Film grain"),
    softness: t("Soft lens"),
    shadowsAmount: t("Colour of dark parts"),
    lightsAmount: t("Colour of bright parts"),
  };
  return names[key] ?? key;
}

export function lookName(t: Translate, name: string): string {
  const names: Record<string, string> = {
    natural: t("Natural"),
    "clean architecture": t("Clean architecture"),
    "real estate bright": t("Real estate bright"),
    magazine: t("Magazine"),
    "nordic calm": t("Nordic calm"),
    "warm evening": t("Warm evening"),
    "golden hour": t("Golden hour"),
    "blue hour": t("Blue hour"),
    "neon night": t("Neon night"),
    winter: t("Winter"),
    "soft film": t("Soft film"),
    cinema: t("Cinema"),
    vivid: t("Vivid"),
    "high contrast": t("High contrast"),
    "black and white": t("Black and white"),
    "warm black and white": t("Warm black and white"),
  };
  return names[name] ?? name;
}

export const numberOf = (g: Grade, key: string): number => num(g[key], 0);

/** The grade with this set; `null` takes it out. */
export function withField(g: Grade, key: string, value: JsonValue | null): Grade {
  const { [key]: _, ...rest } = g;
  return value === null || value === 0 ? rest : { ...rest, [key]: value };
}

/** As the renderers take it: empty when nothing is set. */
export const gradeText = (g: Grade): string => (Object.keys(g).length === 0 ? "" : JSON.stringify(g));

/** A grade written with `gradeText`. */
export function textGrade(text: string): Grade {
  try {
    return asObject(text === "" ? {} : (JSON.parse(text) as JsonValue)) as Grade;
  } catch {
    return {};
  }
}

export const lookOf = (g: Grade): string => str(g.look);
export const lookAmount = (g: Grade): number => num(g.lookAmount, 100);

export function withLook(g: Grade, look: string): Grade {
  const { look: _, lookAmount: __, ...rest } = g;
  return look === "" ? rest : { ...rest, look };
}

export function withLookAmount(g: Grade, amount: number): Grade {
  const { lookAmount: _, ...rest } = g;
  return amount >= 100 ? rest : { ...rest, lookAmount: Math.max(0, amount) };
}

export type CurvePoint = readonly [number, number];

export const curveOf = (g: Grade): readonly CurvePoint[] =>
  asArray(g.curve).map((p) => {
    const point = asArray(p);
    return [num(point[0], 0), num(point[1], 0)] as const;
  });

/** What `render.grade` answers. */
export interface GradeReport {
  grade: Grade;
  /** The camera or the animation has a grade of its own. */
  own: boolean;
  /** Names of all that have. */
  others: readonly string[];
}

export function gradeReport(value: JsonValue | undefined): GradeReport {
  const o = asObject(value);
  return {
    grade: asObject(o.grade) as Grade,
    own: o.own === true,
    others: asArray(o.withTheirOwn).map((n) => str(n)),
  };
}
