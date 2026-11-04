import type { ComponentProps } from "react";
import { cx } from "../cx.ts";

export type ButtonVariant = "default" | "primary" | "ghost";
export type ButtonSize = "md" | "lg";

export interface ButtonProps extends ComponentProps<"button"> {
  variant?: ButtonVariant;
  size?: ButtonSize;
}

const VARIANTS: Record<ButtonVariant, string> = {
  default: "bg-control text-text border border-field-border hover:bg-control-hover active:bg-control-active",
  primary: "bg-accent text-text-on-accent border border-transparent hover:bg-accent-hover",
  ghost: "bg-transparent text-text border border-transparent hover:bg-control-hover active:bg-control-active",
};

const SIZES: Record<ButtonSize, string> = {
  md: "h-(--bc-control-height) px-3 text-ui",
  lg: "h-(--bc-control-height-lg) px-4 text-lg",
};

export function buttonClass(variant: ButtonVariant, size: ButtonSize, className?: string): string {
  return cx(
    "inline-flex items-center justify-center gap-2 rounded-bc whitespace-nowrap select-none",
    "disabled:opacity-50 disabled:pointer-events-none cursor-default",
    VARIANTS[variant],
    SIZES[size],
    className,
  );
}

export function Button({
  variant = "default",
  size = "md",
  type = "button",
  className,
  ...rest
}: ButtonProps) {
  return <button type={type} className={buttonClass(variant, size, className)} {...rest} />;
}
