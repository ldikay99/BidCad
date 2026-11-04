import { useRef, useState } from "react";
import { Popover, type PopoverPresentation } from "../components/Popover.tsx";
import { cx } from "../cx.ts";
import { type ColorCommitReason, ColorPicker, type ColorPickerProps } from "./ColorPicker.tsx";
import { type ColorValue, colorsEqual } from "./colorModel.ts";
import { describeColor, resolveLabels } from "./labels.ts";
import { Swatch } from "./Swatch.tsx";

export interface ColorSwatchButtonProps
  extends Pick<
    ColorPickerProps,
    | "value"
    | "onChange"
    | "recent"
    | "resolvedColor"
    | "allowByLayer"
    | "allowByBlock"
    | "eyeDropper"
    | "labels"
  > {
  /** Apply: see `ColorPicker.onCommit`. */
  onCommit: (value: ColorValue, reason: ColorCommitReason) => void;
  /** The popover closed with a preview that was never applied: the host drops it. */
  onCancel?: () => void;
  /** Accessible name of the button, without the colour (already translated), for example "Layer colour". */
  label: string;
  /** Close the popover after a discrete pick (default true); adjustments keep it open. */
  closeOnPick?: boolean;
  /** `auto` anchors a popover on wide screens and rises as a bottom sheet on phones and short viewports. */
  presentation?: PopoverPresentation;
  size?: "sm" | "md";
  disabled?: boolean;
  /** Draw the swatch only, without the frame (cells of a table that draw their own border). */
  bare?: boolean;
  side?: "top" | "right" | "bottom" | "left";
  align?: "start" | "center" | "end";
  className?: string;
}

/**
 * A colour swatch that is a button: it shows the colour and opens the colour picker (R-39: no colour swatch
 * may look clickable and do nothing). The picker is a popover anchored to the swatch, or a bottom sheet on
 * phones; it stays inside the viewport. Its accessible name is `label` followed by the colour, for example
 * "Layer colour: Index 1, Red".
 */
export function ColorSwatchButton({
  value,
  onChange,
  onCommit,
  onCancel,
  recent,
  resolvedColor,
  allowByLayer,
  allowByBlock,
  eyeDropper,
  labels: labelOverrides,
  label,
  closeOnPick = true,
  presentation = "auto",
  size = "md",
  disabled = false,
  bare = false,
  side = "bottom",
  align = "start",
  className,
}: ColorSwatchButtonProps) {
  const labels = resolveLabels(labelOverrides);
  const [open, setOpen] = useState(false);
  // The last value reported while open that was not applied yet: a close with it pending is a cancel.
  const pending = useRef<ColorValue | null>(null);

  const trigger = (
    <button
      type="button"
      disabled={disabled}
      aria-label={`${label}: ${describeColor(value, labels)}`}
      className={cx("bc-swatch-button", className)}
      data-size={size}
      data-bare={bare ? "" : undefined}
    >
      <Swatch value={value} resolved={resolvedColor} />
    </button>
  );

  return (
    <Popover
      trigger={trigger}
      title={label}
      description={label}
      presentation={presentation}
      open={open}
      onOpenChange={(next) => {
        if (!next && pending.current !== null) {
          pending.current = null;
          onCancel?.();
        }
        setOpen(next);
      }}
      side={side}
      align={align}
      className="bc-color-popover"
    >
      <ColorPicker
        value={value}
        onChange={(next) => {
          pending.current = colorsEqual(next, value) ? null : next;
          onChange?.(next);
        }}
        onCommit={(next, reason) => {
          pending.current = null;
          onCommit(next, reason);
          if (closeOnPick && reason === "pick") setOpen(false);
        }}
        {...(recent === undefined ? {} : { recent })}
        {...(resolvedColor === undefined ? {} : { resolvedColor })}
        {...(allowByLayer === undefined ? {} : { allowByLayer })}
        {...(allowByBlock === undefined ? {} : { allowByBlock })}
        {...(eyeDropper === undefined ? {} : { eyeDropper })}
        {...(labelOverrides === undefined ? {} : { labels: labelOverrides })}
      />
    </Popover>
  );
}
