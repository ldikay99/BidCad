import type { JsonValue } from "@bidcad/engine-client";
import { ALL_SNAP_BITS, OSNAP_OFF_BIT } from "../../snap/modes.ts";
import { asObject, bool, type JsonObject, num, pair, str } from "../common/json.ts";

/** POLARMODE bits. */
const POLAR_RELATIVE = 1;
const POLAR_TRACK_ALL = 2;
const POLAR_ADDITIONAL = 4;
const POLAR_SHIFT_ACQUIRE = 8;
/** AUTOSNAP bits the dialog owns: polar tracking and object snap tracking. */
const AUTOSNAP_POLAR = 8;
const AUTOSNAP_TRACK = 16;

/** What the Drafting Settings dialog edits: the engine's snap, grid, polar, object snap and dynamic input variables. */
export interface DraftingValues {
  snapOn: boolean;
  snapX: number;
  snapY: number;
  gridOn: boolean;
  gridX: number;
  gridY: number;
  gridMajor: number;

  polarOn: boolean;
  /** POLARANG, degrees. */
  polarAngle: number;
  additionalAngles: boolean;
  /** POLARADDANG as the engine words it: degrees separated by `;`. */
  additionalList: string;
  /** Angles are measured from the last segment, not from the X axis. */
  polarRelative: boolean;
  /** Tracking from object snap points uses every polar angle. */
  trackAllPolar: boolean;
  /** Tracking points are acquired with Shift, not by resting on them. */
  shiftAcquire: boolean;

  osnapOn: boolean;
  /** The OSMODE mode bits (without the off switch). */
  osnapModes: number;
  osnapHatch: boolean;
  trackOn: boolean;

  dynOn: boolean;
  /** DYNPIFORMAT: Cartesian (`true`) or polar (`false`) pointer input. */
  dynCartesian: boolean;
  /** DYNPICOORDS: absolute (`true`) or relative (`false`) coordinates. */
  dynAbsolute: boolean;
  dynPrompt: boolean;
  /** DYNDIGRIP: the dimension inputs shown while a grip is stretched (bit mask 0 to 31). */
  dynGripDims: number;
  /** DYNDIVIS: 0 as needed, 1 two at a time, 2 all. */
  dynDimVisibility: number;
}

/** The profile variables the dialog reads and writes (all of them accepted by the `options` command). */
export const DRAFTING_VARS = [
  "SNAPMODE",
  "SNAPUNIT",
  "GRIDMODE",
  "GRIDUNIT",
  "GRIDMAJOR",
  "AUTOSNAP",
  "POLARANG",
  "POLARADDANG",
  "POLARMODE",
  "OSMODE",
  "OSNAPHATCH",
  "DYNMODE",
  "DYNPIFORMAT",
  "DYNPICOORDS",
  "DYNPROMPT",
  "DYNDIGRIP",
  "DYNDIVIS",
] as const;

/** The dialog's values from the profile the `options` command reports (`options` with no parameters). */
export function draftingFromProfile(profile: JsonValue): DraftingValues {
  const p: JsonObject = asObject(profile);
  const [snapX, snapY] = pair(p.SNAPUNIT, [0.5, 0.5]);
  const [gridX, gridY] = pair(p.GRIDUNIT, [0.5, 0.5]);
  const autosnap = num(p.AUTOSNAP, 37);
  const polarMode = num(p.POLARMODE, 0);
  const osmode = num(p.OSMODE, 0);
  return {
    snapOn: bool(p.SNAPMODE),
    snapX,
    snapY,
    gridOn: bool(p.GRIDMODE),
    gridX,
    gridY,
    gridMajor: Math.max(1, Math.trunc(num(p.GRIDMAJOR, 5))),
    polarOn: (autosnap & AUTOSNAP_POLAR) !== 0,
    polarAngle: num(p.POLARANG, 90),
    additionalAngles: (polarMode & POLAR_ADDITIONAL) !== 0,
    additionalList: str(p.POLARADDANG),
    polarRelative: (polarMode & POLAR_RELATIVE) !== 0,
    trackAllPolar: (polarMode & POLAR_TRACK_ALL) !== 0,
    shiftAcquire: (polarMode & POLAR_SHIFT_ACQUIRE) !== 0,
    osnapOn: (osmode & OSNAP_OFF_BIT) === 0,
    osnapModes: osmode & ALL_SNAP_BITS,
    osnapHatch: bool(p.OSNAPHATCH),
    trackOn: (autosnap & AUTOSNAP_TRACK) !== 0,
    dynOn: bool(p.DYNMODE),
    dynCartesian: bool(p.DYNPIFORMAT),
    dynAbsolute: bool(p.DYNPICOORDS),
    dynPrompt: bool(p.DYNPROMPT, true),
    dynGripDims: Math.trunc(num(p.DYNDIGRIP, 31)),
    dynDimVisibility: Math.trunc(num(p.DYNDIVIS, 1)),
  };
}

/**
 * The `options` command's JSON form for what changed: only the variables whose value differs from what the
 * engine reported (`initial`), so applying never rewrites a setting the person did not touch. `autosnap`
 * and `polarMode` are the raw values the engine reported, kept so their other bits survive.
 */
export function draftingParams(
  initial: DraftingValues,
  values: DraftingValues,
  raw: { autosnap: number; polarMode: number },
): JsonObject {
  const out: JsonObject = {};
  const changed = <K extends keyof DraftingValues>(...keys: K[]) =>
    keys.some((k) => initial[k] !== values[k]);
  if (initial.snapOn !== values.snapOn) out.SNAPMODE = values.snapOn ? 1 : 0;
  if (changed("snapX", "snapY")) out.SNAPUNIT = [values.snapX, values.snapY];
  if (initial.gridOn !== values.gridOn) out.GRIDMODE = values.gridOn ? 1 : 0;
  if (changed("gridX", "gridY")) out.GRIDUNIT = [values.gridX, values.gridY];
  if (changed("gridMajor")) out.GRIDMAJOR = values.gridMajor;
  if (changed("polarOn", "trackOn")) {
    const kept = raw.autosnap & ~(AUTOSNAP_POLAR | AUTOSNAP_TRACK);
    out.AUTOSNAP = kept | (values.polarOn ? AUTOSNAP_POLAR : 0) | (values.trackOn ? AUTOSNAP_TRACK : 0);
  }
  if (changed("polarAngle")) out.POLARANG = values.polarAngle;
  if (changed("additionalList")) out.POLARADDANG = values.additionalList;
  if (changed("additionalAngles", "polarRelative", "trackAllPolar", "shiftAcquire")) {
    const kept = raw.polarMode & ~(POLAR_RELATIVE | POLAR_TRACK_ALL | POLAR_ADDITIONAL | POLAR_SHIFT_ACQUIRE);
    out.POLARMODE =
      kept |
      (values.polarRelative ? POLAR_RELATIVE : 0) |
      (values.trackAllPolar ? POLAR_TRACK_ALL : 0) |
      (values.additionalAngles ? POLAR_ADDITIONAL : 0) |
      (values.shiftAcquire ? POLAR_SHIFT_ACQUIRE : 0);
  }
  if (changed("osnapOn", "osnapModes")) {
    out.OSMODE = (values.osnapModes & ALL_SNAP_BITS) | (values.osnapOn ? 0 : OSNAP_OFF_BIT);
  }
  if (changed("osnapHatch")) out.OSNAPHATCH = values.osnapHatch ? 1 : 0;
  if (changed("dynOn")) out.DYNMODE = values.dynOn ? 1 : 0;
  if (changed("dynCartesian")) out.DYNPIFORMAT = values.dynCartesian ? 1 : 0;
  if (changed("dynAbsolute")) out.DYNPICOORDS = values.dynAbsolute ? 1 : 0;
  if (changed("dynPrompt")) out.DYNPROMPT = values.dynPrompt ? 1 : 0;
  if (changed("dynGripDims")) out.DYNDIGRIP = values.dynGripDims;
  if (changed("dynDimVisibility")) out.DYNDIVIS = values.dynDimVisibility;
  return out;
}

export function draftingChanged(initial: DraftingValues, values: DraftingValues): boolean {
  return (Object.keys(initial) as (keyof DraftingValues)[]).some((k) => initial[k] !== values[k]);
}

/** The increment angles the list offers, in degrees. */
export const POLAR_INCREMENTS: readonly number[] = [90, 45, 30, 22.5, 18, 15, 10, 5];

/** Whether the additional angles text is acceptable to the engine: up to ten numbers separated by `;`. */
export function validAngleList(text: string): boolean {
  const parts = text
    .split(";")
    .map((p) => p.trim())
    .filter((p) => p !== "");
  return parts.length <= 10 && parts.every((p) => Number.isFinite(Number(p)));
}
