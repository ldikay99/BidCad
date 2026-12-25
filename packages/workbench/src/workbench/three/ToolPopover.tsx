import { cx, Icon, type IconName, Popover, useTooltip } from "@bidcad/ui-kit";
import { type ReactNode, useState } from "react";
import { useI18n } from "../../i18n/index.ts";

export const TOOL_BUTTON = cx(
  "inline-flex h-(--bc-control-height-lg) min-w-(--bc-control-height-lg) items-center justify-center gap-1.5",
  // Closer together and without words where they would not all have room in one row.
  "rounded-bc border border-transparent px-2 @max-[69rem]:px-1 text-ui text-text cursor-default select-none",
  "hover:bg-control-hover aria-pressed:bg-control aria-pressed:text-accent aria-expanded:bg-control",
  "disabled:opacity-50 disabled:pointer-events-none",
);

export interface ToolButtonProps extends Omit<React.ComponentProps<"button">, "children"> {
  icon: IconName;
  /** Accessible name and tooltip (already translated). */
  label: string;
  /** Short text shown beside the icon where there is room. */
  text?: string;
  badge?: number | undefined;
  /** A badge that counts errors. */
  badgeDanger?: boolean;
}

/** A button of the 3D view's toolbar: an icon with its name as the tooltip. */
export function ToolButton({
  icon,
  label,
  text,
  badge,
  badgeDanger = false,
  className,
  ref,
  ...rest
}: ToolButtonProps) {
  const tooltip = useTooltip({ content: label, side: "top" });
  return (
    <>
      <button
        type="button"
        aria-label={label}
        className={cx(TOOL_BUTTON, className)}
        {...rest}
        {...tooltip.triggerProps}
        ref={(node) => {
          for (const target of [tooltip.ref, ref]) {
            if (typeof target === "function") target(node);
            else if (target) target.current = node;
          }
        }}
      >
        <Icon name={icon} size={20} />
        {text === undefined ? null : (
          <span className="hidden text-xs font-semibold md:inline @max-[69rem]:hidden">{text}</span>
        )}
        {badge === undefined ? null : (
          <span
            className={cx(
              "rounded-full px-1.5 text-xs font-semibold text-chrome-alt",
              badgeDanger ? "bg-danger" : "bg-warn",
            )}
          >
            {badge}
          </span>
        )}
      </button>
      {tooltip.tooltip}
    </>
  );
}

export interface ToolPopoverProps {
  icon: IconName;
  label: string;
  text?: string;
  badge?: number | undefined;
  /** The popover's content; `close` shuts it (after a choice). */
  children: (close: () => void) => ReactNode;
  wide?: boolean;
}

/** A toolbar button that opens a small panel above it (a sheet on a phone). */
export function ToolPopover({ icon, label, text, badge, children, wide = false }: ToolPopoverProps) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  return (
    <Popover
      title={label}
      closeLabel={t("Close")}
      side="top"
      align="center"
      open={open}
      onOpenChange={setOpen}
      className={cx(
        "max-h-[min(70dvh,30rem)] overflow-auto",
        wide ? "w-[min(22rem,calc(100vw-1rem))]" : "w-64",
      )}
      trigger={
        <ToolButton icon={icon} label={label} badge={badge} {...(text === undefined ? {} : { text })} />
      }
    >
      {children(() => setOpen(false))}
    </Popover>
  );
}
