import { lazy, Suspense } from "react";
import type { ThreePanel } from "../../engine/index.ts";

const FromPlanPanel = lazy(() => import("./FromPlanPanel.tsx"));
const ComponentsPanel = lazy(() => import("./ComponentsPanel.tsx"));
const MaterialsPanel = lazy(() => import("./MaterialsPanel.tsx"));
const RenderPanel = lazy(() => import("./RenderPanel.tsx"));
const ColourPanel = lazy(() => import("./colour/ColourPanel.tsx"));
const TourPanel = lazy(() => import("./TourPanel.tsx"));
const StoreysPanel = lazy(() => import("./storeys/StoreysPanel.tsx"));

/** The floating palette that is open. */
export default function PanelHost({ panel }: { panel: ThreePanel }) {
  return (
    <Suspense fallback={null}>
      {panel === "fromPlan" ? <FromPlanPanel /> : null}
      {panel === "components" ? <ComponentsPanel /> : null}
      {panel === "materials" ? <MaterialsPanel /> : null}
      {panel === "render" ? <RenderPanel /> : null}
      {panel === "colour" ? <ColourPanel /> : null}
      {panel === "tours" ? <TourPanel /> : null}
      {panel === "storeys" ? <StoreysPanel /> : null}
    </Suspense>
  );
}
