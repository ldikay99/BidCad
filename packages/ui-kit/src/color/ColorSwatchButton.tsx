import { Suspense, useEffect, useRef, useState } from "react";
import { Popover, type PopoverPresentation } from "../components/Popover.tsx";
import { cx } from "../cx.ts";
import type { ColorCommitReason, ColorPickerProps } from "./ColorPicker.tsx";
import { type ColorValue, colorsEqual } from "./colorModel.ts";
import { describeColor, resolveLabels } from "./labels.ts";
import { LazyColorPicker, preloadColorPicker, preloadColorPickerWhenIdle } from "./lazyPicker.ts";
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
  /** Controlled open state; leave out to let the button manage it. */
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** Accessible name of the close button of the bottom sheet (already translated). */
  closeLabel?: string;
  /** `-1` takes the swatch out of the tab order (cells of a grid that owns the keyboard). */
  tabIndex?: number;
  /** Spoken in place of the colour's description, for a value that is not one colour ("Varies"). */
  valueText?: string;
  /** What to paint when the host knows the exact colour (the engine resolved an index to its own RGB): the swatch shows it, the name stays `value`. */
  paintColor?: ColorValue;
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
 * "Layer colour: Index 1, Red". The swatch is drawn at once; the picker's code is its own chunk that loads on
 * hover, focus or idle time (and at the latest when the popover opens), so it stays out of the first download.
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
  open: openProp,
  onOpenChange,
  closeLabel,
  tabIndex,
  valueText,
  paintColor,
  bare = false,
  side = "bottom",
  align = "start",
  className,
}: ColorSwatchButtonProps) {
  const labels = resolveLabels(labelOverrides);
  const [innerOpen, setInnerOpen] = useState(false);
  const open = openProp ?? innerOpen;
  const setOpen = (next: boolean) => {
    setInnerOpen(next);
    onOpenChange?.(next);
  };
  // The last value reported while open that was not applied yet: a close with it pending is a cancel.
  const pending = useRef<ColorValue | null>(null);
  useEffect(preloadColorPickerWhenIdle, []);

  const trigger = (
    <button
      type="button"
      disabled={disabled}
      tabIndex={tabIndex}
      aria-label={`${label}: ${valueText ?? describeColor(value, labels)}`}
      className={cx("bc-swatch-button", className)}
      onPointerEnter={preloadColorPicker}
      onFocus={preloadColorPicker}
      data-size={size}
      data-bare={bare ? "" : undefined}
    >
      <Swatch value={paintColor ?? value} resolved={resolvedColor} />
    </button>
  );

  return (
    <Popover
      trigger={trigger}
      title={label}
      description={label}
      presentation={presentation}
      {...(closeLabel === undefined ? {} : { closeLabel })}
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
      // Above a dialog it may be opened from (the popover layer is below the dialog layer): Select does the same.
      className="bc-color-popover z-(--bc-z-tooltip)!"
    >
      <Suspense fallback={<div className="bc-color-picker" aria-busy="true" data-loading="" />}>
        <LazyColorPicker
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
      </Suspense>
    </Popover>
  );
}
