import { useI18n } from "../../i18n/index.ts";
import { ModeToggle } from "./ModeToggle.tsx";

/** Status bar: coordinate readout and drafting-mode toggles (bound to the engine in P4.7). */
export function StatusBar() {
  const { t } = useI18n();
  return (
    <footer className="flex h-7 items-center gap-4 border-t border-panel-border bg-chrome-alt px-3">
      <output aria-label={t("Cursor coordinates")} className="min-w-52 font-mono text-text-dim">
        0.0000, 0.0000, 0.0000
      </output>
      <fieldset aria-label={t("Drafting modes")} className="m-0 flex min-w-0 items-center gap-1 border-0 p-0">
        <ModeToggle mode="SNAP" description={t("Snap to grid increments (F9)")} />
        <ModeToggle mode="GRID" description={t("Show the grid (F7)")} defaultPressed />
        <ModeToggle mode="ORTHO" description={t("Restrict movement to horizontal and vertical (F8)")} />
        <ModeToggle mode="POLAR" description={t("Track polar angles (F10)")} />
        <ModeToggle mode="OSNAP" description={t("Snap to object points (F3)")} defaultPressed />
        <ModeToggle mode="OTRACK" description={t("Track from object snap points (F11)")} />
        <ModeToggle mode="DYN" description={t("Show dynamic input near the cursor (F12)")} defaultPressed />
        <ModeToggle mode="LWT" description={t("Show line weights")} />
      </fieldset>
    </footer>
  );
}
