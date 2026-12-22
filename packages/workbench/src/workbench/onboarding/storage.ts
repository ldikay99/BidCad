/**
 * What onboarding remembers in this browser (`localStorage`, one key under the `bidcad:` namespace): the
 * tour was offered once, how far the person got, whether they finished, whether they closed the command
 * hints and the card about moving in 3D, and how large the controls of the 3D view are. Every read and
 * write is guarded: storage can be blocked or full, and the workbench must work (without remembering)
 * when it is.
 */
export const ONBOARDING_KEY = "bidcad:onboarding";

export interface OnboardingData {
  /** The first-run offer was shown (once per browser; never again unless asked for from Help). */
  offered: boolean;
  /** The next step to do (0-based), so a closed tour can be resumed. */
  step: number;
  /** The tour was completed. */
  finished: boolean;
  /** The command hints were dismissed. */
  hintsOff: boolean;
  /** The card about moving in the 3D view was closed. */
  view3dHintsOff: boolean;
  /** The controls that move the 3D view are shown small: from the first use on, or as last chosen. */
  view3dControlsSmall: boolean;
}

export const ONBOARDING_DEFAULTS: OnboardingData = {
  offered: false,
  step: 0,
  finished: false,
  hintsOff: false,
  view3dHintsOff: false,
  view3dControlsSmall: false,
};

/** Where the data lives; a test passes its own so nothing touches the real storage. */
export interface OnboardingStorage {
  read(): OnboardingData;
  write(data: OnboardingData): void;
}

function sanitize(value: unknown): OnboardingData {
  if (typeof value !== "object" || value === null) return ONBOARDING_DEFAULTS;
  const raw = value as Record<string, unknown>;
  const step = typeof raw.step === "number" && Number.isInteger(raw.step) && raw.step >= 0 ? raw.step : 0;
  return {
    offered: raw.offered === true,
    step,
    finished: raw.finished === true,
    hintsOff: raw.hintsOff === true,
    view3dHintsOff: raw.view3dHintsOff === true,
    view3dControlsSmall: raw.view3dControlsSmall === true,
  };
}

/** The browser's `localStorage`, or nothing remembered when it is unavailable. */
export function browserStorage(): OnboardingStorage {
  return {
    read() {
      try {
        const text = localStorage.getItem(ONBOARDING_KEY);
        return text === null ? ONBOARDING_DEFAULTS : sanitize(JSON.parse(text));
      } catch {
        return ONBOARDING_DEFAULTS;
      }
    },
    write(data) {
      try {
        localStorage.setItem(ONBOARDING_KEY, JSON.stringify(data));
      } catch {
        // Blocked or full: the tour simply is not remembered.
      }
    },
  };
}

/** An in-memory storage (tests, and the fallback when nothing may be written). */
export function memoryStorage(initial: OnboardingData = ONBOARDING_DEFAULTS): OnboardingStorage {
  let data = initial;
  return {
    read: () => data,
    write: (next) => {
      data = next;
    },
  };
}
