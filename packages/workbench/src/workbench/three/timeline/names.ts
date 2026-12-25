import type { I18n } from "@bidcad/i18n";
import type { Ease, Shot } from "./animation.ts";

/* What the timeline calls things. */

type T = I18n["t"];

export interface ChannelName {
  name: string;
  /** Digits after the comma. */
  digits: number;
}

/** The channels that can be drawn, in the order they are offered. */
export const CHANNELS = [
  "speed",
  "z",
  "x",
  "y",
  "azimuth",
  "elevation",
  "roll",
  "lens",
  "focus",
  "blur",
  "exposure",
  "sunAltitude",
  "sunAzimuth",
  "plan",
  "build",
] as const;

export function channelNames(t: T): Readonly<Record<string, ChannelName>> {
  return {
    speed: { name: t("Speed"), digits: 2 },
    x: { name: t("Position X"), digits: 2 },
    y: { name: t("Position Y"), digits: 2 },
    z: { name: t("Height"), digits: 2 },
    azimuth: { name: t("Direction"), digits: 0 },
    elevation: { name: t("Up or down"), digits: 0 },
    roll: { name: t("Roll"), digits: 1 },
    lens: { name: t("Lens"), digits: 0 },
    focus: { name: t("Focus"), digits: 2 },
    blur: { name: t("Blur"), digits: 1 },
    exposure: { name: t("Brightness"), digits: 1 },
    sunAltitude: { name: t("Sun height"), digits: 0 },
    sunAzimuth: { name: t("Sun direction"), digits: 0 },
    plan: { name: t("Plan drawn"), digits: 2 },
    build: { name: t("Model built"), digits: 2 },
  };
}

/** The names the engine gives to a film and its shots of the whole house, in the person's language. */
export const filmWords = (t: T) => ({ name: t("Film"), outside: t("Outside") });

export function shotName(t: T, s: Shot): string {
  // The engine calls the ones without a name by their numbers.
  return s.name === "" || s.name === `Shot ${s.shot}` ? t("Shot {n}", { n: s.shot }) : s.name;
}

/** The ready-made curves of time, from the calmest. */
export const EASES = ["auto", "linear", "in", "out", "inOut", "hold"] as const;
export type EaseId = (typeof EASES)[number];

export const EASE_VALUES: Readonly<Record<EaseId, Ease>> = {
  auto: null,
  linear: [0, 0, 1, 1],
  in: [0.42, 0, 1, 1],
  out: [0, 0, 0.58, 1],
  inOut: [0.42, 0, 0.58, 1],
  hold: "hold",
};

export function easeNames(t: T): Readonly<Record<EaseId, string>> {
  return {
    auto: t("Automatic"),
    linear: t("Even"),
    in: t("Soft start"),
    out: t("Soft end"),
    inOut: t("Soft both"),
    hold: t("Hold"),
  };
}

/** The ready-made curve this is; `null`: one of the person's own. */
export function easeId(e: Ease): EaseId | null {
  if (e === null) return "auto";
  if (e === "hold") return "hold";
  return (
    EASES.find((id) => {
      const v = EASE_VALUES[id];
      return v !== null && v !== "hold" && v.every((n, i) => Math.abs(n - (e[i] ?? 0)) < 0.005);
    }) ?? null
  );
}
