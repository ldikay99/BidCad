/*
 * Lengths are asked of the person in metres and sent to the engine in the drawing's units
 * (`metresPerUnit` comes with the 3D view and with the plan report).
 */

/** Drawing units to metres. */
export function metres(units: number, metresPerUnit: number): number {
  return units * metresPerUnit;
}

/** Metres to drawing units. */
export function units(value: number, metresPerUnit: number): number {
  return metresPerUnit > 0 ? value / metresPerUnit : value;
}

/** A length for people: two decimals of a metre, without a trailing zero. */
export function lengthText(valueInUnits: number, metresPerUnit: number, locale: string): string {
  const m = metres(valueInUnits, metresPerUnit);
  return new Intl.NumberFormat(locale, { maximumFractionDigits: Math.abs(m) < 10 ? 2 : 1 }).format(m);
}
