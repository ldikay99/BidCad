import { useI18n } from "../../i18n/index.ts";
import { useStatusSlot } from "../shell/StatusSlot.tsx";
import { CoordinatesReadout } from "./CoordinatesReadout.tsx";
import { LayoutTabs } from "./LayoutTabs.tsx";
import { ModeToggle } from "./ModeToggle.tsx";
import { OfflineIndicator } from "./OfflineIndicator.tsx";

/** Status bar: model/layout tabs, coordinate readout and the drafting-mode toggles bound to the engine. */
export function StatusBar() {
  const { t } = useI18n();
  const slot = useStatusSlot();
  return (
    <footer className="flex h-7 items-center gap-4 border-t border-panel-border bg-chrome-alt px-3">
      <LayoutTabs />
      <CoordinatesReadout />
      <fieldset aria-label={t("Drafting modes")} className="m-0 flex min-w-0 items-center gap-1 border-0 p-0">
        <ModeToggle mode="SNAP" description={t("Snap to grid increments (F9)")} />
        <ModeToggle mode="GRID" description={t("Show the grid (F7)")} />
        <ModeToggle mode="ORTHO" description={t("Restrict movement to horizontal and vertical (F8)")} />
        <ModeToggle mode="POLAR" description={t("Track polar angles (F10)")} />
        <ModeToggle mode="OSNAP" description={t("Snap to object points (F3)")} />
        <ModeToggle mode="OTRACK" description={t("Track from object snap points (F11)")} />
        <ModeToggle mode="DYN" description={t("Show dynamic input near the cursor (F12)")} />
        <ModeToggle mode="LWT" description={t("Show line weights")} />
        <ModeToggle mode="QP" description={t("Show a small properties panel beside the selected objects")} />
      </fieldset>
      <div className="ms-auto flex shrink-0 items-center gap-2">
        <OfflineIndicator />
        {slot}
      </div>
    </footer>
  );
}
