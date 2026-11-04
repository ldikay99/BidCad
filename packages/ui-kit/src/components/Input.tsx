import type { ComponentProps } from "react";
import { cx } from "../cx.ts";

/** The look of a single-line field; also used by controls that wrap an input. */
export const INPUT_CLASSES = cx(
  "h-(--bc-control-height) w-full min-w-0 rounded-bc border border-field-border bg-field px-2 text-ui text-text outline-none",
  "placeholder:text-text-faint focus:border-focus-ring aria-invalid:border-danger",
  "disabled:text-text-faint disabled:opacity-70",
);

export type InputProps = ComponentProps<"input">;

/** A dense single-line text or number field. */
export function Input({ className, type = "text", ...rest }: InputProps) {
  return <input type={type} className={cx(INPUT_CLASSES, className)} {...rest} />;
}
