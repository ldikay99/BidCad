import { Toggle as TogglePrimitive } from "radix-ui";
import type { ComponentProps } from "react";
import { cx } from "../cx.ts";

export type ToggleProps = ComponentProps<typeof TogglePrimitive.Root>;

/** A two-state button (`aria-pressed`); the pressed state is also shown with an accent colour. */
export function Toggle({ className, ...rest }: ToggleProps) {
  return (
    <TogglePrimitive.Root
      className={cx(
        "inline-flex h-(--bc-control-height) items-center justify-center rounded-bc border border-transparent px-3 text-xs",
        "font-semibold tracking-wide text-text-dim cursor-default select-none",
        "hover:bg-control-hover aria-pressed:text-accent aria-pressed:bg-control",
        "aria-pressed:border-field-border",
        className,
      )}
      {...rest}
    />
  );
}
