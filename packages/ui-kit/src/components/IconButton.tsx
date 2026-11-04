import type { ComponentProps } from "react";
import { cx } from "../cx.ts";
import { Icon, type IconName } from "../icons/Icon.tsx";
import { Tooltip } from "./Tooltip.tsx";

export interface IconButtonProps extends Omit<ComponentProps<"button">, "children" | "aria-label"> {
  icon: IconName;
  /** Accessible name and tooltip text (already translated). */
  label: string;
  /** Icon size in CSS pixels. */
  iconSize?: number;
}

/** A square icon-only button: always named, with a tooltip. */
export function IconButton({
  icon,
  label,
  iconSize = 16,
  type = "button",
  className,
  disabled,
  ...rest
}: IconButtonProps) {
  const classes = cx(
    "inline-flex size-(--bc-control-height) items-center justify-center rounded-bc border border-transparent bg-transparent",
    "text-text hover:bg-control-hover active:bg-control-active cursor-default",
    "disabled:opacity-50 disabled:pointer-events-none",
    className,
  );
  const button = (
    <button type={type} aria-label={label} className={classes} disabled={disabled} {...rest}>
      <Icon name={icon} size={iconSize} />
    </button>
  );
  if (disabled) {
    // A disabled button cannot be hovered, so the tooltip hangs on a wrapper.
    return (
      <Tooltip content={label}>
        <span className="inline-flex">{button}</span>
      </Tooltip>
    );
  }
  return <Tooltip content={label}>{button}</Tooltip>;
}
