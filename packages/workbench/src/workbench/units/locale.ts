/** The decimal separator of a locale (`,` in Spanish, `.` in English), as `Intl` formats numbers. */
export function decimalSeparator(locale: string): string {
  const part = new Intl.NumberFormat(locale).formatToParts(1.5).find((p) => p.type === "decimal");
  return part?.value ?? ".";
}

/**
 * Writes the decimal points of a formatted number text with the locale's separator, so unit samples and
 * number fields agree with the other numbers the interface shows (the Lineweight list, for one). Only a
 * point between two digits changes; separators, fractions and symbols are kept as they are.
 */
export function localizeDecimals(text: string, locale: string): string {
  const separator = decimalSeparator(locale);
  if (separator === ".") return text;
  return text.replace(/(\d)\.(?=\d)/g, `$1${separator}`);
}
