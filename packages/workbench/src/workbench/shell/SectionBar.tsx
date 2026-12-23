import { Icon } from "@bidcad/ui-kit";
import type { ReactNode } from "react";
import { useFocusTarget } from "./regions.ts";

/**
 * A closed section of a dock: its title on one line, which opens it again. `trailing` keeps the dock's own
 * buttons in reach.
 */
export function SectionBar({
  title,
  name,
  focusId,
  onOpen,
  trailing,
}: {
  title: string;
  /** The accessible name; it holds the title (already translated). */
  name: string;
  focusId: string;
  onOpen: () => void;
  trailing?: ReactNode;
}) {
  const ref = useFocusTarget(focusId);
  return (
    <div className="flex shrink-0 items-center gap-1 border-b border-panel-border bg-chrome-alt pe-1">
      <button
        ref={ref}
        type="button"
        aria-label={name}
        aria-expanded={false}
        onClick={onOpen}
        className="flex min-h-(--bc-control-height) min-w-0 flex-1 cursor-default items-center gap-1 px-1 text-start text-xs font-semibold tracking-wide text-text-dim uppercase hover:bg-control-hover hover:text-text"
      >
        <Icon name="chevron-right" size={16} className="shrink-0" />
        <span className="truncate">{title}</span>
      </button>
      {trailing}
    </div>
  );
}
