import type { PwaStore } from "./store.ts";

/** Chromium's `beforeinstallprompt` event (not in the DOM typings: it is not a standard yet). */
export interface InstallPromptEvent extends Event {
  prompt(): Promise<void>;
  readonly userChoice: Promise<{ outcome: "accepted" | "dismissed" }>;
}

/** What `install()` came to. */
export type InstallResult = "accepted" | "dismissed" | "unavailable";

export interface InstallController {
  /** Shows the browser's install dialog (from a click); `unavailable` when the browser offered none. */
  install(): Promise<InstallResult>;
}

/**
 * Keeps the browser's install offer until the person asks for it: the event is held back (so the browser
 * does not show its own banner at a random moment) and `store.installable` says a button may be shown.
 * Installing, or the browser reporting the app installed, takes the offer away.
 */
export function captureInstallPrompt(target: EventTarget, store: PwaStore): InstallController {
  let offer: InstallPromptEvent | null = null;
  target.addEventListener("beforeinstallprompt", (event) => {
    event.preventDefault();
    offer = event as InstallPromptEvent;
    store.set({ installable: true });
  });
  target.addEventListener("appinstalled", () => {
    offer = null;
    store.set({ installable: false });
  });
  return {
    async install() {
      const current = offer;
      if (current === null) return "unavailable";
      // An event can be used once.
      offer = null;
      store.set({ installable: false });
      try {
        await current.prompt();
        return (await current.userChoice).outcome;
      } catch {
        return "unavailable";
      }
    },
  };
}
