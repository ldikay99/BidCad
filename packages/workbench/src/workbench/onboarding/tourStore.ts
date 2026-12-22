import { createStore, type StoreApi } from "zustand/vanilla";
import { STEP_COUNT } from "./stepCount.ts";
import { browserStorage, type OnboardingStorage } from "./storage.ts";

/**
 * What the onboarding surfaces show right now:
 *  - `off`: nothing (the usual state);
 *  - `offer`: the first-run card asking whether to take the tour;
 *  - `running`: the tour card for `step`;
 *  - `finish`: the closing card after the last step.
 */
export type TourMode = "off" | "offer" | "running" | "finish";

export interface TourState {
  mode: TourMode;
  /** The step shown (`running`) or the one to resume (`off`), 0-based. */
  step: number;
  /** The tour was completed once. */
  finished: boolean;
  /** The Getting Started dialog (Help menu) is open. */
  gettingStarted: boolean;
  /** The command hints were dismissed. */
  hintsOff: boolean;
  /** The card about moving in 3D was closed. */
  view3dHintsOff: boolean;
  /** The controls that move the 3D view are shown small. */
  view3dControlsSmall: boolean;
  /** Shows the first-run offer once per browser (never again when it was shown before). */
  offerOnce(): void;
  /** Starts the tour: from the saved step, or from the beginning. */
  start(options?: { restart?: boolean }): void;
  /** Moves to a step (clamped); past the last one the tour finishes. */
  goTo(step: number): void;
  /** Closes the card; the step is kept so the tour can be resumed from Help. */
  close(): void;
  /** Ends the tour as done. */
  finish(): void;
  openGettingStarted(): void;
  closeGettingStarted(): void;
  dismissHints(): void;
  /** The first time the person knows how to move: the controls get out of the way too. */
  dismissView3dHints(): void;
  setView3dControlsSmall(small: boolean): void;
}

/** One tour state per workbench; `storage` remembers it in the browser. */
export function createTourStore(storage: OnboardingStorage = browserStorage()): StoreApi<TourState> {
  const saved = storage.read();
  const remember = (state: TourState, patch: Partial<TourState>) => {
    const next = { ...state, ...patch };
    storage.write({
      offered: storage.read().offered || next.mode === "offer" || next.mode === "running",
      step: next.step,
      finished: next.finished,
      hintsOff: next.hintsOff,
      view3dHintsOff: next.view3dHintsOff,
      view3dControlsSmall: next.view3dControlsSmall,
    });
  };
  return createStore<TourState>()((set, get) => {
    const update = (patch: Partial<TourState>) => {
      remember(get(), patch);
      set(patch);
    };
    return {
      mode: "off",
      step: Math.min(saved.step, STEP_COUNT - 1),
      finished: saved.finished,
      gettingStarted: false,
      hintsOff: saved.hintsOff,
      view3dHintsOff: saved.view3dHintsOff,
      view3dControlsSmall: saved.view3dControlsSmall,
      offerOnce() {
        if (storage.read().offered || get().mode !== "off") return;
        update({ mode: "offer" });
      },
      start(options) {
        const restart = options?.restart === true || get().finished;
        update({ mode: "running", gettingStarted: false, step: restart ? 0 : get().step, finished: false });
      },
      goTo(step) {
        if (step >= STEP_COUNT) {
          update({ mode: "finish", step: 0, finished: true });
          return;
        }
        update({ mode: "running", step: Math.max(0, step) });
      },
      close() {
        update({ mode: "off" });
      },
      finish() {
        update({ mode: "off", step: 0, finished: true });
      },
      openGettingStarted() {
        set({ gettingStarted: true });
      },
      closeGettingStarted() {
        set({ gettingStarted: false });
      },
      dismissHints() {
        update({ hintsOff: true });
      },
      dismissView3dHints() {
        if (!get().view3dHintsOff) update({ view3dHintsOff: true, view3dControlsSmall: true });
      },
      setView3dControlsSmall(small) {
        update({ view3dControlsSmall: small });
      },
    };
  });
}
