import { Button, cx, Icon, Popover } from "@bidcad/ui-kit";
import type { ComponentProps } from "react";
import { useI18n } from "../../i18n/index.ts";
import { useStatusSlot } from "../shell/StatusSlot.tsx";
import { ViewSwitch } from "../three/ViewSwitch.tsx";
import { CoordinatesReadout } from "./CoordinatesReadout.tsx";
import { LayoutTabs } from "./LayoutTabs.tsx";
import { ModeToggle } from "./ModeToggle.tsx";
import { MODES, type ModeName } from "./modes.ts";
import { OfflineIndicator } from "./OfflineIndicator.tsx";

/**
 * How much of the status bar fits: `full` shows the nine drafting toggles, `compact` the four used most
 * and a "Drafting aids" button for the rest, `aids` only the button.
 */
export type StatusBarMode = "full" | "compact" | "aids";

/** The toggles that stay in the bar when it is compact (the rest are in "Drafting aids"). */
const COMPACT_MODES: readonly ModeName[] = ["SNAP", "GRID", "ORTHO", "OSNAP"];

/** What each mode does, with its shortcut: the tooltip of its toggle (already translated). */
export function useModeDescriptions(): Readonly<Record<ModeName, string>> {
  const { t } = useI18n();
  return {
    SNAP: t("Snap to grid increments (F9)"),
    GRID: t("Show the grid (F7)"),
    ORTHO: t("Restrict movement to horizontal and vertical (F8)"),
    POLAR: t("Track polar angles (F10)"),
    OSNAP: t("Snap to object points (F3)"),
    OTRACK: t("Track from object snap points (F11)"),
    DYN: t("Show dynamic input near the cursor (F12)"),
    LWT: t("Show line weights"),
    QP: t("Show a small properties panel beside the selected objects"),
  };
}

/** Status bar: model/layout tabs, coordinate readout and the drafting-mode toggles bound to the engine. */
export function StatusBar({ mode = "full" }: { mode?: StatusBarMode }) {
  const { t } = useI18n();
  const slot = useStatusSlot();
  const descriptions = useModeDescriptions();
  const inline = mode === "full" ? MODES.map((m) => m.mode) : mode === "compact" ? COMPACT_MODES : [];
  return (
    <footer className="flex min-h-7 min-w-0 items-center gap-3 overflow-x-auto border-t border-panel-border bg-chrome-alt px-3 py-0.5 pb-[max(0.125rem,var(--bc-safe-bottom))]">
      <ViewSwitch />
      <LayoutTabs />
      <CoordinatesReadout />
      {inline.length === 0 ? null : (
        <fieldset
          aria-label={t("Drafting modes")}
          className="m-0 flex min-w-0 shrink-0 items-center gap-1 border-0 p-0"
        >
          {inline.map((name) => (
            <ModeToggle key={name} mode={name} description={descriptions[name]} />
          ))}
        </fieldset>
      )}
      {mode === "full" ? null : <DraftingAids trigger={<AidsButton />} />}
      <div className="ms-auto flex shrink-0 items-center gap-2">
        <OfflineIndicator />
        {slot}
      </div>
    </footer>
  );
}

/** The "Drafting aids" button of the status bar. */
function AidsButton(props: ComponentProps<"button">) {
  const { t } = useI18n();
  return (
    <Button variant="ghost" className="shrink-0" {...props}>
      <Icon name="drafting-aids" size={16} />
      {t("Drafting aids")}
    </Button>
  );
}

/**
 * All nine drafting toggles in a popover anchored to its trigger, or a bottom sheet on a phone. The
 * toggles are the status bar's own (`aria-pressed`, the same names), only larger.
 */
export function DraftingAids({ trigger }: { trigger: ComponentProps<typeof Popover>["trigger"] }) {
  const { t } = useI18n();
  const descriptions = useModeDescriptions();
  return (
    <Popover
      title={t("Drafting aids")}
      description={t("Turn the drafting aids on and off.")}
      closeLabel={t("Close")}
      side="top"
      align="end"
      trigger={trigger}
      className="w-[min(22rem,calc(100vw-1rem))]"
    >
      <fieldset aria-label={t("Drafting modes")} className="m-0 grid grid-cols-3 gap-2 border-0 p-0">
        {MODES.map((m) => (
          <ModeToggle
            key={m.mode}
            mode={m.mode}
            description={descriptions[m.mode]}
            className={cx("h-(--bc-control-height-lg) w-full")}
          />
        ))}
      </fieldset>
    </Popover>
  );
}
