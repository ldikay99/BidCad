import { Checkbox as CheckboxPrimitive } from "radix-ui";
import { type ComponentProps, type ReactNode, useId } from "react";
import { cx } from "../cx.ts";

export interface CheckboxProps extends Omit<ComponentProps<typeof CheckboxPrimitive.Root>, "children"> {
  /** The visible label (already translated); it also names the control. */
  children: ReactNode;
  /** Classes of the wrapping element. */
  labelClassName?: string;
}

/** A labelled checkbox. `checked` may be `"indeterminate"` for a mixed state. */
export function Checkbox({ children, className, labelClassName, id, ...rest }: CheckboxProps) {
  const generated = useId();
  const inputId = id ?? generated;
  return (
    <span className={cx("inline-flex items-center gap-2 text-ui text-text", labelClassName)}>
      <CheckboxPrimitive.Root
        id={inputId}
        className={cx(
          "inline-flex size-(--bc-check-size) shrink-0 items-center justify-center rounded-sm border border-field-border bg-field",
          "text-text outline-none focus-visible:outline-2 focus-visible:outline-focus-ring",
          "data-[state=checked]:border-accent data-[state=checked]:bg-accent",
          "data-[state=indeterminate]:border-accent",
          "disabled:opacity-50",
          className,
        )}
        {...rest}
      >
        <CheckboxPrimitive.Indicator className="text-text-on-accent">
          <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" focusable="false">
            <path d="M2.5 6.5 5 9l4.5-5.5" fill="none" stroke="currentColor" strokeWidth="1.8" />
          </svg>
        </CheckboxPrimitive.Indicator>
      </CheckboxPrimitive.Root>
      <label htmlFor={inputId} className="cursor-default select-none">
        {children}
      </label>
    </span>
  );
}
