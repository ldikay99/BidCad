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
  if (preference === "auto") return systemLight ? "light" : "dark";
  return preference;
}

/** The theme in force right now, following the system preference while the choice is `auto`. */
export function useEffectiveTheme(): EffectiveTheme {
  const preference = useUi((state) => state.theme);
  const systemLight = useSyncExternalStore(subscribeToScheme, systemPrefersLight, () => false);
  return resolveTheme(preference, systemLight);
}

/** Writes the choice to `<html data-theme>`; `auto` removes it so the stylesheet follows the system. */
export function applyTheme(preference: ThemePreference): void {
  const root = document.documentElement;
  if (preference === "auto") delete root.dataset.theme;
  else root.dataset.theme = preference;
}

/** Keeps `<html data-theme>` in step with the stored choice. Returns the unsubscribe function. */
export function startThemeSync(): () => void {
  applyTheme(useUi.getState().theme);
  return useUi.subscribe((state, previous) => {
    if (state.theme !== previous.theme) applyTheme(state.theme);
  });
}
