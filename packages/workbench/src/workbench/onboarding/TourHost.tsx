import { usePortalContainer } from "@bidcad/ui-kit";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { useEngineState } from "../../engine/index.ts";
import { useOnboarding } from "./OnboardingProvider.tsx";
import { type Scope, scopeOf } from "./scope.ts";

const TourCards = lazy(() => import("./TourCards.tsx").then((m) => ({ default: m.TourCards })));

/**
 * Mounted once in the workbench: offers the tour on the first visit and hosts the tour's cards. It renders
 * nothing while the tour is off, and the cards' code (a separate chunk) is fetched only when one shows.
 */
export function TourHost() {
  const { store } = useOnboarding();
  const mode = useStore(store, (s) => s.mode);
  const ready = useEngineState((s) => s.status === "ready");

  // Offered once per browser, to people (not to automation: a driven browser has no use for a card).
  useEffect(() => {
    if (ready && !isAutomated()) store.getState().offerOnce();
  }, [ready, store]);

  // The controls the cards point at are inside this workbench; its overlays are not (they live in the portal).
  const marker = useRef<HTMLSpanElement | null>(null);
  const portal = usePortalContainer();
  const [root, setRoot] = useState<Scope | null>(null);
  useEffect(() => {
    setRoot(
      scopeOf(marker.current?.closest(".bidcad-root") ?? document, ...(portal === null ? [] : [portal])),
    );
  }, [portal]);

  return (
    <>
      <span ref={marker} hidden />
      {root === null || mode === "off" ? null : (
        <Suspense fallback={null}>
          <TourCards root={root} />
        </Suspense>
      )}
    </>
  );
}

/** A browser driven by a test or an agent (`navigator.webdriver`) is never shown the first-run offer. */
function isAutomated(): boolean {
  return typeof navigator !== "undefined" && navigator.webdriver === true;
}
