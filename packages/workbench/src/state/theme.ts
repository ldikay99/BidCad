import { useSyncExternalStore } from "react";
import { type ThemePreference, useUi } from "./ui.ts";

export type EffectiveTheme = "dark" | "light";

const LIGHT_QUERY = "(prefers-color-scheme: light)";

function systemPrefersLight(): boolean {
  return typeof matchMedia === "function" && matchMedia(LIGHT_QUERY).matches;
}

function subscribeToScheme(onChange: () => void): () => void {
  if (typeof matchMedia !== "function") return () => {};
  const query = matchMedia(LIGHT_QUERY);
  query.addEventListener("change", onChange);
  return () => query.removeEventListener("change", onChange);
}

export function resolveTheme(preference: ThemePreference, systemLight: boolean): EffectiveTheme {
  if (preference === "system") return systemLight ? "light" : "dark";
  return preference;
}

/** The theme in force right now, following the system preference while the choice is `system`. */
export function useEffectiveTheme(): EffectiveTheme {
  const preference = useUi((state) => state.theme);
  const systemLight = useSyncExternalStore(subscribeToScheme, systemPrefersLight, () => false);
  return resolveTheme(preference, systemLight);
}
