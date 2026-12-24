import type { JsonValue } from "@bidcad/engine-client";
import type { I18n } from "@bidcad/i18n";
import type { EngineSession } from "../../../engine/index.ts";
import { asArray, asObject, num, str } from "../../dialogs/common/json.ts";
import type { Rgb } from "../swatch.ts";

/** A layer as the engine keeps it: only what differs from the usual of its kind. */
export type Layer = Readonly<Record<string, JsonValue>> & { readonly kind: string };

/** What the engine says of a kind of layer (`material.layer.kinds`). */
export interface LayerKind {
  kind: string;
  amount: number;
  scale: number;
  scaleFrom: number;
  scaleTo: number;
  blend: string;
  space: string;
  color: Rgb | null;
  roughness: number | null;
  height: number | null;
  speed: number | null;
}

export interface LayerMask {
  by: string;
  from: number;
  to: number;
}

export interface LayerKinds {
  /** Most layers of a material. */
  most: number;
  kinds: readonly LayerKind[];
  masks: readonly LayerMask[];
  blends: readonly string[];
}

const maybe = (v: JsonValue | undefined): number | null => (typeof v === "number" ? v : null);
const rgbOf = (v: JsonValue | undefined): Rgb | null => {
  const c = asArray(v).map((x) => num(x, 0));
  return c.length === 3 ? [c[0] ?? 0, c[1] ?? 0, c[2] ?? 0] : null;
};

export function layerKindsOf(value: JsonValue | undefined): LayerKinds {
  const all = asObject(value);
  return {
    most: num(all.most, 6),
    kinds: asArray(all.kinds).map((item) => {
      const k = asObject(item);
      return {
        kind: str(k.kind),
        amount: num(k.amount, 0.5),
        scale: num(k.scale, 0.2),
        scaleFrom: num(k.scaleFrom, 0.01),
        scaleTo: num(k.scaleTo, 20),
        blend: str(k.blend, "mix"),
        space: str(k.space, "object"),
        color: rgbOf(k.color),
        roughness: maybe(k.roughness),
        height: maybe(k.height),
        speed: maybe(k.speed),
      };
    }),
    masks: asArray(all.masks).map((item) => {
      const m = asObject(item);
      return { by: str(m.by), from: num(m.from, 0), to: num(m.to, 1) };
    }),
    blends: asArray(all.blends).map((b) => str(b)),
  };
}

export async function loadLayerKinds(session: EngineSession): Promise<LayerKinds> {
  return layerKindsOf(await session.runCommand("material.layer.kinds", {}));
}

export function layersOf(material: Readonly<Record<string, JsonValue>>): Layer[] {
  return asArray(material.layers).map((l) => {
    const o = asObject(l);
    return { ...o, kind: str(o.kind) };
  });
}

/** What a layer has, its own or that of its kind. */
export function layerValues(l: Layer, kinds: LayerKinds) {
  const k = kinds.kinds.find((k) => k.kind === l.kind);
  const mask = asObject(l.mask);
  const by = str(mask.by, "none");
  const usual = kinds.masks.find((m) => m.by === by);
  return {
    on: l.on !== false,
    amount: num(l.amount, k?.amount ?? 0.5),
    scale: num(l.scale, k?.scale ?? 0.2),
    scaleFrom: k?.scaleFrom ?? 0.001,
    scaleTo: k?.scaleTo ?? 20,
    seed: num(l.seed, 0),
    color: rgbOf(l.color) ?? k?.color ?? null,
    roughness: maybe(l.roughness) ?? k?.roughness ?? null,
    height: maybe(l.height) ?? k?.height ?? null,
    speed: maybe(l.speed) ?? k?.speed ?? null,
    blend: str(l.blend, k?.blend ?? "mix"),
    space: str(l.space, k?.space ?? "object"),
    mask: { by, from: num(mask.from, usual?.from ?? 0), to: num(mask.to, usual?.to ?? 1) },
  };
}

/** The picture of a material with these layers changes with time. */
export const moves = (layers: readonly Layer[], kinds: LayerKinds | null): boolean =>
  kinds !== null &&
  layers.some((l) => {
    const v = layerValues(l, kinds);
    return v.on && v.amount > 0 && (v.speed ?? 0) !== 0;
  });

/** Sizes go from hairs to houses: a slider moves through them by their logarithm, 0 to 1000. */
export const toSlider = (v: number, from: number, to: number): number =>
  Math.round((Math.log(Math.min(to, Math.max(from, v)) / from) / Math.log(to / from)) * 1000);
export const fromSlider = (s: number, from: number, to: number): number =>
  Number((from * (to / from) ** (s / 1000)).toPrecision(3));

/** Fields that a material leaves out when they do nothing: what "as it was" has to put back. */
const PLAIN: Readonly<Record<string, JsonValue>> = {
  sheen: 0,
  anisotropy: 0,
  thin: 0,
  coatRoughness: 0.08,
  iridescence: 0,
  layers: [],
};

/** All fields of a material for `material.edit`, so that nothing of a change stays. */
export function whole(material: Readonly<Record<string, JsonValue>>): Record<string, JsonValue> {
  const { name: _name, inDrawing: _in, ...fields } = material;
  return { ...PLAIN, ...fields };
}

/** Lengths of layers, from micrometres to metres. */
export function lengthText(metres: number, locale: string): string {
  const size = Math.abs(metres);
  const [k, unit] = size >= 1 ? [1, "m"] : size >= 0.01 ? [100, "cm"] : [1000, "mm"];
  const n = new Intl.NumberFormat(locale, { maximumSignificantDigits: 3 }).format(metres * k);
  return `${n} ${unit}`;
}

export function layerNames(t: I18n["t"]): Readonly<Record<string, string>> {
  return {
    noise: t("Mottled tone"),
    clouds: t("Soft patches"),
    cells: t("Rounded pieces"),
    scratches: t("Scratches"),
    fingerprints: t("Fingerprints"),
    dust: t("Dust"),
    wear: t("Worn edges"),
    stains: t("Stains"),
    rainStreaks: t("Rain streaks"),
    wet: t("Wet with puddles"),
    ripples: t("Ripples"),
    moss: t("Moss"),
    snow: t("Snow"),
    weave: t("Woven threads"),
    brushed: t("Brushed lines"),
    flakes: t("Metal flakes"),
    gradient: t("Another colour above"),
    glow: t("Pulsing light"),
    screen: t("Scrolling screen"),
    drops: t("Drops of rain"),
    room: t("Rooms behind windows"),
    picture: t("Picture"),
  };
}

export function maskNames(t: I18n["t"]): Readonly<Record<string, string>> {
  return {
    none: t("Everywhere"),
    height: t("By height"),
    slope: t("What looks up"),
    edge: t("Along the edges"),
    noise: t("In patches"),
    ground: t("Near the ground"),
  };
}

export function blendNames(t: I18n["t"]): Readonly<Record<string, string>> {
  return {
    mix: t("Covers"),
    multiply: t("Darkens"),
    screen: t("Brightens"),
    add: t("Adds light"),
  };
}
