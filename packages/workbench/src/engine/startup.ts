/** The region subtag (`GB` in `en-GB`, `419` in `es-419`) of a locale tag, or `""` when it has none. */
function regionOf(tag: string): string {
  const parts = tag.split(/[-_]/).slice(1);
  return parts.find((part) => /^([A-Za-z]{2}|\d{3})$/.test(part)) ?? "";
}

/**
 * The locale tag the engine sets up the untouched first drawing for. The interface opens in English
 * whatever the browser language, so the drawing's units follow the browser's region, not the interface
 * language: `en` + `en-GB` gives `en-GB` (metric), `en` + `es-ES` gives `en-ES` (metric), `en` + `en-US`
 * gives `en-US` (inches). A browser locale without a region gives the interface language alone (`en`,
 * inches). The tag only carries the region to the engine; no text is ever localized from it.
 */
export function startupLocale(language: string, browserLocale: string): string {
  const primary = (tag: string) => tag.split(/[-_]/, 1)[0]?.toLowerCase() ?? "";
  if (browserLocale.length === 0) return language;
  if (primary(browserLocale) === primary(language)) return browserLocale;
  const region = regionOf(browserLocale);
  return region === "" ? language : `${language}-${region}`;
}

/** The engine's first drawing is in inches (en-US); every other locale needs the startup setup. */
export function needsStartupSetup(locale: string): boolean {
  return !/^en([-_]US)?$/i.test(locale);
}

/** The browser remembers here (`localStorage`) that the workbench was opened before. */
export const VISITED_KEY = "bidcad:visited";

/** What decides whether the very first visit starts on the Start page. */
export interface FirstRunFacts {
  /** The standalone app: the person's own files, not a host that supplies the drawing. */
  localFiles: boolean;
  /** The browser is driven by a test or an agent (`navigator.webdriver`). */
  automated: boolean;
  /** The workbench was opened in this browser before. */
  visited: boolean;
  /** Files in the recent list. */
  recentFiles: number;
  /** The engine restored drawings from the crash-recovery journal. */
  recovered: boolean;
  /** The drawings the engine holds right now, with whether each has changes. */
  docs: readonly { dirty: boolean }[];
}

/**
 * The very first visit of a person lands on the Start page (New, Open, the samples, the tour) instead of in
 * an empty "Drawing1" they never asked for. That needs a browser nobody drove, with no stored sign of an
 * earlier visit and no recent files, the standalone app (an embedding host decides what opens for itself),
 * and an engine holding only its own untouched first drawing.
 */
export function showsStartPageOnFirstRun(facts: FirstRunFacts): boolean {
  if (!facts.localFiles || facts.automated || facts.visited || facts.recovered) return false;
  if (facts.recentFiles > 0) return false;
  return facts.docs.length === 1 && facts.docs[0]?.dirty === false;
}

const decisions = new WeakMap<object, Promise<void>>();

/** Records the pending first-run decision of one workbench (its engine session). */
export function registerFirstRunDecision(owner: object, decision: Promise<void>): void {
  decisions.set(owner, decision);
}

/**
 * Resolves once the first-run decision of this workbench is made (the Start page is up, or the first drawing
 * stays); at once when there is nothing to decide. What depends on a drawing being open (the tour's offer)
 * waits for it, so it never flashes up over a drawing that is about to be closed.
 */
export function firstRunDecision(owner: object): Promise<void> {
  return decisions.get(owner) ?? Promise.resolve();
}

/** A browser driven by a test or an agent (`navigator.webdriver`). */
export function isAutomated(): boolean {
  return typeof navigator !== "undefined" && navigator.webdriver === true;
}

/** The browser's memory of an earlier visit; blocked storage reads as "visited" so nobody is surprised. */
export function readVisited(): boolean {
  try {
    return localStorage.getItem(VISITED_KEY) !== null;
  } catch {
    return true;
  }
}

/** Remembers that the workbench was opened (a blocked or full storage just forgets). */
export function writeVisited(): void {
  try {
    localStorage.setItem(VISITED_KEY, "1");
  } catch {
    // Not remembered.
  }
}
