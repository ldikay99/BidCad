import { cx, Icon, type IconName } from "@bidcad/ui-kit";
import { useFocusTarget } from "./regions.ts";

/** The edge a closed region leaves its strip at. */
export type StripEdge = "left" | "right" | "top" | "bottom";

export interface StripTab {
  /** The visible name of what opens (already translated). */
  label: string;
  /** The accessible name; it holds the visible one (already translated). */
  name: string;
  icon: IconName;
  /** The focus requests this tab answers, for example `open:tools`. */
  focusIds: readonly string[];
  onOpen: () => void;
}

const EDGES: Readonly<Record<StripEdge, string>> = {
  left: "flex-col border-e",
  right: "flex-col border-s",
  top: "flex-row border-b",
  bottom: "flex-row border-t",
};

/**
 * The thin strip that stays at the edge of a closed region: one tab for each thing it opens, named along
 * the strip, open with one click.
 */
export function ClosedStrip({ edge, tabs }: { edge: StripEdge; tabs: readonly StripTab[] }) {
  return (
    <div
      data-bc-strip={edge}
      className={cx(
        "flex min-h-0 shrink-0 gap-1 overflow-auto border-panel-border bg-chrome-alt p-0.5",
        EDGES[edge],
      )}
    >
      {tabs.map((tab) => (
        <Tab key={tab.name} tab={tab} upright={edge === "left" || edge === "right"} />
      ))}
    </div>
  );
}

function Tab({ tab, upright }: { tab: StripTab; upright: boolean }) {
  const ref = useFocusTarget(...tab.focusIds);
  return (
    <button
      ref={ref}
      type="button"
      aria-label={tab.name}
      aria-expanded={false}
      onClick={tab.onOpen}
      className={cx(
        "flex shrink-0 cursor-default items-center gap-2 rounded-bc border border-field-border bg-control",
        "text-xs font-semibold text-text select-none hover:border-accent hover:bg-control-hover active:bg-control-active",
        upright
          ? "w-[max(1.5rem,var(--bc-control-height))] flex-col py-2"
          : "h-[max(1.5rem,var(--bc-control-height))] px-3",
      )}
    >
      <Icon name={tab.icon} size={16} />
      <span className={upright ? "[writing-mode:vertical-rl]" : undefined}>{tab.label}</span>
    </button>
  );
}
