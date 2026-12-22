import { Slider as SliderPrimitive } from "radix-ui";
import { cx } from "../cx.ts";

export interface SliderProps {
  value: number;
  min: number;
  max: number;
  step?: number;
  /** Called while the thumb moves (pointer and keys). */
  onValueChange: (value: number) => void;
  /** Called when a drag ends or a key is released. */
  onValueCommit?: (value: number) => void;
  /** Accessible name of the thumb (already translated). */
  label: string;
  /** What assistive technology reads for the current value (already translated). */
  valueText?: string;
  disabled?: boolean;
  className?: string;
}

/**
 * A horizontal slider (never the native range input): arrows step, PageUp and PageDown step by ten,
 * Home and End jump to the ends. Styles: controls.css.
 */
export function Slider({
  value,
  min,
  max,
  step = 1,
  onValueChange,
  onValueCommit,
  label,
  valueText,
  disabled = false,
  className,
}: SliderProps) {
  const first = (values: number[], then: (v: number) => void) => {
    const next = values[0];
    if (next !== undefined) then(next);
  };
  return (
    <SliderPrimitive.Root
      className={cx("bc-slider", className)}
      value={[Math.min(max, Math.max(min, value))]}
      min={min}
      max={max}
      step={step}
      disabled={disabled}
      onValueChange={(values) => first(values, onValueChange)}
      {...(onValueCommit === undefined
        ? {}
        : { onValueCommit: (values: number[]) => first(values, onValueCommit) })}
    >
      <SliderPrimitive.Track className="bc-slider-track">
        <SliderPrimitive.Range className="bc-slider-range" />
      </SliderPrimitive.Track>
      <SliderPrimitive.Thumb
        className="bc-slider-thumb"
        aria-label={label}
        {...(valueText === undefined ? {} : { "aria-valuetext": valueText })}
      />
    </SliderPrimitive.Root>
  );
}
