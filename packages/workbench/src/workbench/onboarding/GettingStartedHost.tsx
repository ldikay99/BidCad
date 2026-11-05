import { lazy, Suspense } from "react";
import { useStore } from "zustand";
import { useOnboarding } from "./OnboardingProvider.tsx";

const GettingStarted = lazy(() =>
  import("./GettingStarted.tsx").then((m) => ({ default: m.GettingStarted })),
);

/** Help > Getting Started: its dialog is a separate chunk, fetched the first time the menu item is used. */
export function GettingStartedHost() {
  const { store } = useOnboarding();
  const open = useStore(store, (s) => s.gettingStarted);
  return open ? (
    <Suspense fallback={null}>
      <GettingStarted />
    </Suspense>
  ) : null;
}
