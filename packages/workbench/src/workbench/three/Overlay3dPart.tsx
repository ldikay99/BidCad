import { cx, Icon, IconButton, type IconName } from "@bidcad/ui-kit";
import type { ReactNode } from "react";
import type { RegionKey } from "../../state/ui.ts";
import { useFocusTarget, useRegion } from "../shell/regions.ts";

/**
 * A control that lies over the 3D view and can be put away: its own small button closes it, and a tab stays
 * at its place that brings it back. `closeAt` says where that button stands: on the control's corner (for a
 * control with an empty corner), before its top, or above its end. The last two cover none of its buttons,
 * and "above" takes no width from a control that wraps to the room it has.
 */
export function Overlay3dPart({
  region,
  tab,
  icon,
  openName,
  closeName,
  closeAt = "corner",
  children,
}: {
  region: RegionKey;
  /** The visible text of the tab (already translated). */
  tab: string;
  icon: IconName;
  /** The accessible names of the tab and of the close button (already translated). */
  openName: string;
  closeName: string;
  closeAt?: "corner" | "before" | "above";
  children: ReactNode;
}) {
  const part = useRegion(region);
  const openRef = useFocusTarget(`open:${region}`);
  const closeRef = useFocusTarget(`close:${region}`);
  if (!part.open) {
    return (
      <button
        ref={openRef}
        type="button"
        aria-label={openName}
        aria-expanded={false}
        onClick={part.reopen}
        className="pointer-events-auto flex min-h-(--bc-control-height) cursor-default items-center gap-1.5 rounded-bc border border-field-border bg-chrome-alt/95 px-2 text-xs font-semibold text-text shadow-lg hover:border-accent hover:bg-control-hover"
      >
        <Icon name={icon} size={16} />
        {tab}
      </button>
    );
  }
  return (
    <div
      className={cx("relative flex max-w-full", closeAt === "before" && "flex-row-reverse items-start gap-1")}
    >
      {children}
      <IconButton
        ref={closeRef}
        icon="close"
        label={closeName}
        iconSize={12}
        onClick={part.close}
        className={cx(
          "pointer-events-auto shrink-0 border-panel-border! bg-chrome-alt/95! text-text-dim hover:text-text",
          closeAt === "corner" && "absolute -top-1 -left-1 size-5!",
          closeAt === "above" && "absolute end-0 bottom-full mb-0.5 size-5!",
        )}
      />
    </div>
  );
}
