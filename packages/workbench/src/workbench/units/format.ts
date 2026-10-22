/*
 * Display of lengths and angles in the drawing's units (LUNITS/LUPREC and AUNITS/AUPREC). This only turns
 * numbers into text for the interface (the coordinate readout and the Units dialog preview); what a
 * length or an angle is, and every conversion of drawing data, stays in the engine.
 */

/** LUNITS: 1 scientific, 2 decimal, 3 engineering, 4 architectural, 5 fractional. */
export type LengthType = 1 | 2 | 3 | 4 | 5;
/** AUNITS: 0 decimal degrees, 1 degrees/minutes/seconds, 2 gradians, 3 radians, 4 surveyor's units. */
export type AngleType = 0 | 1 | 2 | 3 | 4;

export const LENGTH_TYPES: readonly LengthType[] = [1, 2, 3, 4, 5];
export const ANGLE_TYPES: readonly AngleType[] = [0, 1, 2, 3, 4];
export const MAX_PRECISION = 8;

export function isLengthType(value: number): value is LengthType {
  return value === 1 || value === 2 || value === 3 || value === 4 || value === 5;
}

export function isAngleType(value: number): value is AngleType {
  return value === 0 || value === 1 || value === 2 || value === 3 || value === 4;
}

function clampPrecision(precision: number): number {
  return Number.isFinite(precision) ? Math.min(MAX_PRECISION, Math.max(0, Math.trunc(precision))) : 4;
}

const NOT_A_NUMBER = "—";

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

function scientific(value: number, precision: number): string {
  const [mantissa = "", exponent = "0"] = value.toExponential(precision).split("e");
  const exp = Number(exponent);
  return `${mantissa}E${exp < 0 ? "-" : "+"}${pad2(Math.abs(exp))}`;
}

/** `whole n/d` with the fraction reduced, `whole` alone when it is exact. */
function mixedFraction(inches: number, precision: number): string {
  const denominator = 2 ** clampPrecision(precision);
  let units = Math.round(Math.abs(inches) * denominator);
  const whole = Math.floor(units / denominator);
  units -= whole * denominator;
  if (units === 0) return String(whole);
  let n = units;
  let d = denominator;
  while (n % 2 === 0) {
    n /= 2;
    d /= 2;
  }
  return whole === 0 ? `${n}/${d}` : `${whole} ${n}/${d}`;
}

/** A length as the drawing's units show it (`value` in drawing units; engineering and architectural read them as inches). */
export function formatLength(value: number, type: number, precision: number): string {
  if (!Number.isFinite(value)) return NOT_A_NUMBER;
  const places = clampPrecision(precision);
  const sign = value < 0 ? "-" : "";
  switch (type) {
    case 1:
      return scientific(value, places);
    case 3: {
      const total = Math.abs(value);
      const feet = Math.floor(total / 12);
      const inches = (total - feet * 12).toFixed(places);
      // Rounding must not show 12".
      if (Number(inches) >= 12) return `${sign}${feet + 1}'-${(0).toFixed(places)}"`;
      return `${sign}${feet}'-${inches}"`;
    }
    case 4: {
      const denominator = 2 ** places;
      const total = Math.round(Math.abs(value) * denominator) / denominator;
      let feet = Math.floor(total / 12);
      let inches = total - feet * 12;
      if (inches >= 12) {
        feet += 1;
        inches = 0;
      }
      return `${sign}${feet}'-${mixedFraction(inches, places)}"`;
    }
    case 5:
      return `${sign}${mixedFraction(value, places)}`;
    default:
      return value.toFixed(places);
  }
}

/** The coordinate readout: x, y and z in the drawing's length units. */
export function formatPoint(x: number, y: number, type: number, precision: number): string {
  return `${formatLength(x, type, precision)}, ${formatLength(y, type, precision)}, ${formatLength(0, type, precision)}`;
}

function dms(degrees: number, precision: number): string {
  const places = clampPrecision(precision);
  const sign = degrees < 0 ? "-" : "";
  const secondsTotal =
    Math.round(Math.abs(degrees) * 3600 * 10 ** Math.max(0, places - 2)) / 10 ** Math.max(0, places - 2);
  if (places === 0) return `${sign}${Math.round(Math.abs(degrees))}d`;
  if (places === 1) {
    const minutes = Math.round(Math.abs(degrees) * 60);
    return `${sign}${Math.floor(minutes / 60)}d${pad2(minutes % 60)}'`;
  }
  const d = Math.floor(secondsTotal / 3600);
  const m = Math.floor((secondsTotal - d * 3600) / 60);
  const s = secondsTotal - d * 3600 - m * 60;
  const seconds = s.toFixed(places - 2);
  return `${sign}${d}d${pad2(m)}'${s < 10 ? `0${seconds}` : seconds}"`;
}

/** The surveyor's bearing of an angle measured counter-clockwise from east (`N 45d E`). */
function bearing(degrees: number, precision: number): string {
  const a = ((degrees % 360) + 360) % 360;
  if (a === 0) return "E";
  if (a === 90) return "N";
  if (a === 180) return "W";
  if (a === 270) return "S";
  const [ns, offset, ew] =
    a < 90
      ? (["N", 90 - a, "E"] as const)
      : a < 180
        ? (["N", a - 90, "W"] as const)
        : a < 270
          ? (["S", 270 - a, "W"] as const)
          : (["S", a - 270, "E"] as const);
  return `${ns} ${dms(offset, precision)} ${ew}`;
}

/** An angle (in degrees, counter-clockwise from east) as the drawing's angle units show it. */
export function formatAngle(degrees: number, type: number, precision: number): string {
  if (!Number.isFinite(degrees)) return NOT_A_NUMBER;
  const places = clampPrecision(precision);
  switch (type) {
    case 1:
      return dms(degrees, places);
    case 2:
      return `${((degrees * 400) / 360).toFixed(places)}g`;
    case 3:
      return `${((degrees * Math.PI) / 180).toFixed(places)}r`;
    case 4:
      return bearing(degrees, places);
    default:
      return degrees.toFixed(places);
  }
}

/** The choices of the length precision list for a type, from 0 to 8 (each is a sample of the format). */
export function lengthPrecisionSamples(type: number): string[] {
  return Array.from({ length: MAX_PRECISION + 1 }, (_, p) => {
    switch (type) {
      case 1:
        return `${(0).toFixed(p)}E+00`;
      case 3:
        return `0'-${(0).toFixed(p)}"`;
      case 4:
        return p === 0 ? `0'-0"` : `0'-0/${2 ** p}"`;
      case 5:
        return p === 0 ? "0" : `0/${2 ** p}`;
      default:
        return (0).toFixed(p);
    }
  });
}

/** The choices of the angle precision list for a type, from 0 to 8. */
export function anglePrecisionSamples(type: number): string[] {
  return Array.from({ length: MAX_PRECISION + 1 }, (_, p) => {
    const seconds = p <= 2 ? "" : `.${"0".repeat(p - 2)}`;
    const dmsText = p === 0 ? "0d" : p === 1 ? "0d00'" : `0d00'00${seconds}"`;
    switch (type) {
      case 1:
        return dmsText;
      case 2:
        return `${(0).toFixed(p)}g`;
      case 3:
        return `${(0).toFixed(p)}r`;
      case 4:
        return `N ${dmsText} E`;
      default:
        return (0).toFixed(p);
    }
  });
}
