/* The place and time the person asked the sun for (the engine keeps only the resulting direction). */

export interface SunPlace {
  /** 1 to 365. */
  day: number;
  /** Minutes after midnight. */
  minutes: number;
  latitude: number;
  longitude: number;
}

export const DEFAULT_PLACE: SunPlace = { day: 172, minutes: 14 * 60, latitude: 40, longitude: 0 };

/** The year the day of the year is read in (not a leap year). */
const YEAR = 2026;

/** "2026-06-21" for the 172nd day. */
export function dateText(day: number): string {
  return new Date(Date.UTC(YEAR, 0, day)).toISOString().slice(0, 10);
}

/** "14:30". */
export function timeText(minutes: number): string {
  const m = Math.max(0, Math.min(24 * 60 - 1, Math.round(minutes)));
  return `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
}

/** "June 21" in the person's language. */
export function dayName(day: number, locale: string): string {
  return new Intl.DateTimeFormat(locale, { month: "long", day: "numeric", timeZone: "UTC" }).format(
    new Date(Date.UTC(YEAR, 0, day)),
  );
}
