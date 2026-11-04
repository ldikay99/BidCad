import { createContext, type ReactNode, useContext, useSyncExternalStore } from "react";
import { isAtLeast, MEDIA_QUERIES, type WidthClass } from "./tokens.ts";

/** What `useBreakpoint()` reports about the viewport. The object is shared: never mutate it. */
export interface Breakpoint {
  /** Width class: `xs` < 480, `s` 480-767, `m` 768-1099, `l` 1100-1439, `xl` from 1440 CSS pixels. */
  readonly width: WidthClass;
  /** Viewport height below 480 px: a phone held sideways, or the on-screen keyboard is up. */
  readonly short: boolean;
  /** The primary pointer is a finger (`pointer: coarse`). */
  readonly coarse: boolean;
  /** Viewport width from 1920 px: the optional UI scale applies. */
  readonly large: boolean;
}

/** The server and first-paint default: a desktop viewport with a mouse. */
const DEFAULT: Breakpoint = { width: "xl", short: false, coarse: false, large: false };

const cache = new Map<string, Breakpoint>();

/** One shared object per combination, so the snapshot is referentially stable between renders. */
function breakpointOf(width: WidthClass, short: boolean, coarse: boolean, large: boolean): Breakpoint {
  const key = `${width}|${short ? 1 : 0}|${coarse ? 1 : 0}|${large ? 1 : 0}`;
  let value = cache.get(key);
  if (value === undefined) {
    value = { width, short, coarse, large };
    cache.set(key, value);
  }
  return value;
}

const QUERY_LIST = [
  MEDIA_QUERIES.s,
  MEDIA_QUERIES.m,
  MEDIA_QUERIES.l,
  MEDIA_QUERIES.xl,
  MEDIA_QUERIES.large,
  MEDIA_QUERIES.short,
  MEDIA_QUERIES.coarse,
] as const;

function canMatch(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function";
}

function snapshot(): Breakpoint {
  if (!canMatch()) return DEFAULT;
  const [s, m, l, xl, large, short, coarse] = QUERY_LIST.map((query) => window.matchMedia(query).matches);
  let width: WidthClass = "xs";
  if (xl) width = "xl";
  else if (l) width = "l";
  else if (m) width = "m";
  else if (s) width = "s";
  return breakpointOf(width, short === true, coarse === true, large === true);
}

function subscribe(onChange: () => void): () => void {
  if (!canMatch()) return () => {};
  const lists = QUERY_LIST.map((query) => window.matchMedia(query));
  for (const list of lists) list.addEventListener("change", onChange);
  return () => {
    for (const list of lists) list.removeEventListener("change", onChange);
  };
}

const getServerSnapshot = (): Breakpoint => DEFAULT;

const BreakpointContext = createContext<Breakpoint | null>(null);

export interface BreakpointProviderProps {
  /** The viewport to report instead of the real one (tests, galleries, embedding hosts). */
  value: { width: WidthClass; short?: boolean; coarse?: boolean; large?: boolean };
  children?: ReactNode;
}

/** Overrides `useBreakpoint()` for its subtree, for example to render the shell at a fixed breakpoint. */
export function BreakpointProvider({ value, children }: BreakpointProviderProps) {
  const resolved = breakpointOf(
    value.width,
    value.short ?? false,
    value.coarse ?? false,
    value.large ?? false,
  );
  return <BreakpointContext.Provider value={resolved}>{children}</BreakpointContext.Provider>;
}

/**
 * The viewport class, kept in step with `matchMedia`: it re-renders only when a class, the short-height
 * flag or the pointer type changes, not on every resize pixel. Server render and a browser without
 * `matchMedia` report a desktop viewport (`xl`, not short, fine pointer).
 */
export function useBreakpoint(): Breakpoint {
  const live = useSyncExternalStore(subscribe, snapshot, getServerSnapshot);
  const override = useContext(BreakpointContext);
  return override ?? live;
}

/** True when the viewport is `min` or wider: `useAtLeast("l")` means the docks fit. */
export function useAtLeast(min: WidthClass): boolean {
  return isAtLeast(useBreakpoint().width, min);
}

/** Where each shell region lives at a given viewport (docs/design/responsive.md, section 3). */
export interface ShellLayout {
  /** The menu bar row, or one "Menu" button that opens the menu in a drawer. */
  menu: "bar" | "button";
  /** The quick access toolbar in its own row, or merged into the header (Undo and Redo only). */
  quickAccess: "row" | "header";
  /** The file tab strip, or the "Drawings" dropdown in the header. */
  fileTabs: "strip" | "dropdown";
  /** Tool sets: resizable dock, icon rail with flyout, left drawer ("Tools"), or bottom bar item. */
  tools: "dock" | "rail" | "drawer" | "bottom-bar";
  /** Palettes: resizable dock, right drawer, or bottom drawer ("Layers", "Properties"). */
  palettes: "dock" | "drawer" | "bottom-drawer";
  /** The command line: floating panel over the canvas, or one docked row above the status bar. */
  commandLine: "floating" | "docked-row";
  /** Status bar: every drafting toggle, four plus "Drafting aids", coordinates plus "Drafting aids", or the bottom bar. */
  statusBar: "full" | "compact" | "aids" | "bottom-bar";
  /** Dialogs: centred dialog, or a full-screen sheet with a pinned footer. */
  dialogs: "dialog" | "sheet";
  /** Resizable-dock splitters exist (never on touch screens, never when docks collapse). */
  splitters: boolean;
}

/** The layout of every shell region for a viewport. Pure: the same table as the design document. */
export function shellLayoutFor(bp: Breakpoint): ShellLayout {
  const { width, short, coarse } = bp;
  const atLeast = (min: WidthClass) => isAtLeast(width, min);
  const bottomBar = width === "xs" && !short;
  const roomy = atLeast("m") && !short;
  return {
    menu: atLeast("l") ? "bar" : "button",
    quickAccess: roomy ? "row" : "header",
    fileTabs: roomy ? "strip" : "dropdown",
    tools: atLeast("xl") ? "dock" : atLeast("m") ? "rail" : bottomBar ? "bottom-bar" : "drawer",
    palettes: atLeast("l") ? "dock" : bottomBar ? "bottom-drawer" : "drawer",
    commandLine: roomy ? "floating" : "docked-row",
    statusBar: bottomBar ? "bottom-bar" : atLeast("xl") ? "full" : atLeast("m") ? "compact" : "aids",
    dialogs: width === "xs" || short ? "sheet" : "dialog",
    splitters: atLeast("l") && !coarse,
  };
}
