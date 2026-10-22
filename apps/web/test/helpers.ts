import { STORAGE_KEY, UI_DEFAULTS, useUi } from "../src/state/ui.ts";

/** Resets persisted UI preferences and the document attributes they drive. */
export function resetUi(language: "en" | "auto" = "en"): void {
  localStorage.removeItem(STORAGE_KEY);
  // English by default: the test browser may prefer another language.
  useUi.setState({ ...UI_DEFAULTS, language });
  delete document.documentElement.dataset.theme;
  document.documentElement.lang = "en";
  document.documentElement.dir = "ltr";
}
