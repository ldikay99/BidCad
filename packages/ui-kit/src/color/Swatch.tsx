import type { CSSProperties } from "react";
import { cx } from "../cx.ts";
import { type ColorValue, colorToCss } from "./colorModel.ts";

export interface SwatchProps {
  value: ColorValue;
  /** What a ByLayer or ByBlock value resolves to (the layer or block colour), if known. */
  resolved?: ColorValue | undefined;
  className?: string;
}

/**
 * A square of colour. A value that nothing resolves (ByLayer, ByBlock) shows a checkerboard so it is never
 * mistaken for a colour. Decorative: the control that holds it carries the accessible name.
 */
export function Swatch({ value, resolved, className }: SwatchProps) {
  const css = colorToCss(value, resolved);
  const style = css === null ? undefined : ({ "--bc-swatch": css } as CSSProperties);
  return (
    <span
      aria-hidden="true"
      className={cx("bc-swatch", className)}
      data-kind={value.kind}
      data-unresolved={css === null ? "" : undefined}
      style={style}
    />
  );
}
