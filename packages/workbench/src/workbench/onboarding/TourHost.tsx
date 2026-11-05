import { usePortalContainer } from "@bidcad/ui-kit";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { firstRunDecision, isAutomated } from "../../engine/startup.ts";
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

  // Offered once per browser, to people (not to automation: a driven browser has no use for a card), and
  // over a drawing: the first visit's Start page has the tour's button itself, and a later visit's drawing
  // gets the offer then. It waits for the first-run decision, so it never shows over a drawing that is
  // about to be closed.
  const session = useEngineSession();
  useEffect(() => {
    if (!ready || isAutomated()) return;
    let live = true;
    void firstRunDecision(session).then(() => {
      if (live && session.store.getState().docs.length > 0) store.getState().offerOnce();
    });
    return () => {
      live = false;
    };
  }, [ready, session, store]);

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
