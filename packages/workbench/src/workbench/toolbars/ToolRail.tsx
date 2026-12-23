import { cx, Icon, type IconName, Popover, Tooltip } from "@bidcad/ui-kit";
import { type ComponentProps, type ReactNode, useState } from "react";
import { useI18n } from "../../i18n/index.ts";
import { useMenuText } from "../menus/useMenuText.ts";
import { ToolGrid } from "./ToolSets.tsx";
import { TOOL_SET_ICON, TOOL_SETS, type ToolSetId } from "./toolsets.ts";

/**
 * The tool sets as one column of icons (narrower screens, or by choice), one button per set. A button opens a flyout with the
 * set's tool grid beside the rail; choosing a tool starts its command and closes the flyout, so the drawing
 * is never covered for longer than a pick.
 */
export function ToolRail({ header }: { header?: ReactNode }) {
  const { t } = useI18n();
  const text = useMenuText();
  const [open, setOpen] = useState<ToolSetId | null>(null);
  return (
    <nav
      aria-label={t("Tool sets")}
      className="flex min-h-0 w-(--bc-rail-width) shrink-0 flex-col items-center gap-1 overflow-y-auto border-e border-panel-border bg-panel py-1"
    >
      {header}
      {TOOL_SETS.map((set) => {
        const label = text(set.label);
        const name = t("{name} tools", { name: label });
        return (
          <Popover
            key={set.id}
            presentation="popover"
            side="right"
            align="start"
            title={name}
            open={open === set.id}
            onOpenChange={(next) => setOpen(next ? set.id : null)}
            className="w-[min(18rem,calc(100vw-var(--bc-rail-width)-1rem))]"
            trigger={<RailButton label={name} icon={TOOL_SET_ICON[set.id]} />}
          >
            <p className="m-0 mb-2 text-xs font-semibold tracking-wide text-text-dim uppercase">{label}</p>
            <ToolGrid set={set.id} onPick={() => setOpen(null)} />
          </Popover>
        );
      })}
    </nav>
  );
}

interface RailButtonProps extends Omit<ComponentProps<"button">, "children" | "aria-label"> {
  label: string;
  icon: IconName;
}

/** An icon button of the rail with a tooltip at its right; it takes the props a popover trigger passes. */
function RailButton({ label, icon, className, ...rest }: RailButtonProps) {
  return (
    <Tooltip content={label} side="right">
      <button
        type="button"
        aria-label={label}
        className={cx(
          "inline-flex size-[max(2.5rem,var(--bc-control-height))] shrink-0 items-center justify-center rounded-bc border border-transparent",
          "bg-transparent text-text cursor-default hover:bg-control-hover active:bg-control-active",
          "aria-expanded:border-field-border aria-expanded:bg-control",
          className,
        )}
        {...rest}
      >
        <Icon name={icon} size={20} />
      </button>
    </Tooltip>
  );
}
