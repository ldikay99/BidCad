import { EngineCrashed } from "@bidcad/engine-client";
import { createContext, type ReactNode, useContext, useState } from "react";
import { type StoreApi, useStore } from "zustand";
import { openFailure } from "../../engine/fileErrors.ts";
import { useEngineSession, useFileActions } from "../../engine/index.ts";
import { addNotice } from "../../engine/store.ts";
import { type SampleInfo, sampleDrawingUrl } from "./samples.ts";
import type { OnboardingStorage } from "./storage.ts";
import { createTourStore, type TourState } from "./tourStore.ts";

interface OnboardingValue {
  store: StoreApi<TourState>;
  /** The sample being fetched and opened, if any. */
  opening: SampleInfo["id"] | null;
  /** Opens a sample as a new drawing (nothing is fetched before this is called). */
  openSample(sample: SampleInfo): Promise<void>;
  /** Starts (or resumes) the tour, making a drawing first when none is open. */
  startTour(options?: { restart?: boolean }): Promise<void>;
}

const OnboardingContext = createContext<OnboardingValue | null>(null);

export interface OnboardingProviderProps {
  /** Where the tour's progress is remembered; the browser's storage unless a test passes its own. */
  storage?: OnboardingStorage | undefined;
  children: ReactNode;
}

/**
 * The onboarding state of one workbench: the tour, the hints and the samples. It lives next to the engine
 * hooks so the tour and the Start page share one source of truth.
 */
export function OnboardingProvider({ storage, children }: OnboardingProviderProps) {
  const session = useEngineSession();
  const files = useFileActions();
  const [store] = useState(() => createTourStore(storage));
  const [opening, setOpening] = useState<SampleInfo["id"] | null>(null);

  const openSample = async (sample: SampleInfo) => {
    if (opening !== null) return;
    setOpening(sample.id);
    try {
      const response = await fetch(sampleDrawingUrl(sample.id));
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      const bytes = await response.arrayBuffer();
      store.getState().closeGettingStarted();
      // Straight to the engine, not through `files.openBytes`: a sample is not a file of the person's, so it
      // does not go in the recent files (there would be nothing to open again).
      const reply = await session.call("doc.open", { name: sample.fileName, restore: false }, { bytes });
      if (reply.value.warnings.length > 0) {
        addNotice(session.store, {
          code: "fileWarnings",
          detail: reply.value.warnings.join("; "),
          tone: "info",
        });
      }
    } catch (e) {
      if (e instanceof EngineCrashed) return;
      const technical = e instanceof Error ? e.message : String(e);
      addNotice(session.store, {
        code: "openFailed",
        reason: openFailure(e),
        detail: sample.fileName,
        technical,
        tone: "error",
      });
    } finally {
      setOpening(null);
    }
  };

  const startTour = async (options?: { restart?: boolean }) => {
    if (session.store.getState().docs.length === 0) await files.newDrawing();
    store.getState().start(options);
  };

  return <OnboardingContext value={{ store, opening, openSample, startTour }}>{children}</OnboardingContext>;
}

/** The onboarding of this workbench, or `null` where there is none (a menu rendered on its own). */
export function useOnboardingOptional(): OnboardingValue | null {
  return useContext(OnboardingContext);
}

export function useOnboarding(): OnboardingValue {
  const value = useContext(OnboardingContext);
  if (value === null) throw new Error("useOnboarding must be used inside <OnboardingProvider>");
  return value;
}

/** A narrow selection of the tour state. */
export function useTour<T>(selector: (state: TourState) => T): T {
  return useStore(useOnboarding().store, selector);
}
