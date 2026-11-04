import { RadioGroup as RadioGroupPrimitive } from "radix-ui";
import { type ComponentProps, type ReactNode, useId } from "react";
import { cx } from "../cx.ts";

export function RadioGroup({ className, ...rest }: ComponentProps<typeof RadioGroupPrimitive.Root>) {
  return <RadioGroupPrimitive.Root className={cx("flex flex-col gap-1", className)} {...rest} />;
}

export interface RadioProps extends Omit<ComponentProps<typeof RadioGroupPrimitive.Item>, "children"> {
  /** The visible label (already translated). */
  children: ReactNode;
}

/** One choice of a `RadioGroup`, labelled. */
export function Radio({ children, className, id, ...rest }: RadioProps) {
  const generated = useId();
  const inputId = id ?? generated;
  return (
    <span className="inline-flex items-center gap-2 text-ui text-text">
      <RadioGroupPrimitive.Item
        id={inputId}
        className={cx(
          "inline-flex size-(--bc-check-size) shrink-0 items-center justify-center rounded-full border border-field-border bg-field",
          "outline-none focus-visible:outline-2 focus-visible:outline-focus-ring",
          "data-[state=checked]:border-accent disabled:opacity-50",
          className,
        )}
        {...rest}
      >
        <RadioGroupPrimitive.Indicator className="block size-2 rounded-full bg-accent" />
      </RadioGroupPrimitive.Item>
      <label htmlFor={inputId} className="cursor-default select-none">
        {children}
      </label>
    </span>
  );
}

export interface RadioTileProps extends ComponentProps<typeof RadioGroupPrimitive.Item> {
  /** The accessible name (already translated): the tile's content is usually a picture. */
  "aria-label": string;
}

/** A choice of a `RadioGroup` drawn as a square tile around its children (a picture, a swatch). */
export function RadioTile({ className, children, ...rest }: RadioTileProps) {
  return (
    <RadioGroupPrimitive.Item
      className={cx(
        "inline-flex size-9 items-center justify-center rounded-bc border border-field-border bg-field text-text",
        "outline-none cursor-default hover:bg-control-hover focus-visible:outline-2 focus-visible:outline-focus-ring",
        "data-[state=checked]:border-accent data-[state=checked]:bg-control-active",
        className,
      )}
      {...rest}
    >
      {children}
    </RadioGroupPrimitive.Item>
  );
}
