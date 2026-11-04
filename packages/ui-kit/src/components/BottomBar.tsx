import type { ComponentProps } from "react";
import { cx } from "../cx.ts";
import { Icon, type IconName } from "../icons/Icon.tsx";

export interface BottomBarProps extends Omit<ComponentProps<"div">, "role" | "aria-label"> {
  /** Accessible name of the bar (already translated), for example "Workspace". */
  label: string;
}

/**
 * The XS shell's bottom bar (Tools, Layers, Properties, Drafting aids): a row of large buttons at the
 * bottom edge, above the home indicator. Its height is `--bc-bottom-bar-height` plus the safe-area inset.
 */
export function BottomBar({ label, className, ...rest }: BottomBarProps) {
  return <div role="toolbar" aria-label={label} className={cx("bc-bottom-bar", className)} {...rest} />;
}

export interface BottomBarItemProps extends Omit<ComponentProps<"button">, "children" | "aria-label"> {
  icon: IconName;
  /** Visible label and accessible name (already translated), for example "Layers". */
  label: string;
  /** The panel it opens is shown: highlights the item and sets `aria-pressed`. */
  active?: boolean;
}

/** One button of the bottom bar: an icon above its label, at least 44 px high. */
export function BottomBarItem({
  icon,
  label,
  active,
  type = "button",
  className,
  ...rest
}: BottomBarItemProps) {
  return (
    <button
      type={type}
      className={cx("bc-bottom-bar-item", className)}
      {...(active === undefined ? {} : { "aria-pressed": active })}
      {...rest}
    >
      <Icon name={icon} size={20} />
      <span>{label}</span>
    </button>
  );
}
