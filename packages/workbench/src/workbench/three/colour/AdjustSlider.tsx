import { IconButton, Slider } from "@bidcad/ui-kit";
import { useI18n } from "../../../i18n/index.ts";
import { type Adjustment, adjustmentName } from "./grades.ts";

/** One adjustment: its name, its value, the slider under them, and the button that takes it back. */
export function AdjustSlider({
  of,
  value,
  label,
  onTry,
  onKeep,
}: {
  of: Adjustment;
  value: number;
  /** Another name than that of the adjustment. */
  label?: string;
  onTry: (value: number) => void;
  onKeep: (value: number) => void;
}) {
  const { t, locale } = useI18n();
  const name = label ?? adjustmentName(t, of.key);
  const digits = of.step < 1 ? 2 : 0;
  const text = new Intl.NumberFormat(locale, {
    signDisplay: of.min < 0 ? "exceptZero" : "auto",
    maximumFractionDigits: digits,
  }).format(value);
  return (
    <div className="grid grid-cols-[1fr_auto_1.5rem] items-center gap-x-1">
      <span aria-hidden="true" className="truncate text-xs text-text-dim">
        {name}
      </span>
      <span aria-hidden="true" className="text-end text-xs tabular-nums">
        {text}
      </span>
      {value === 0 ? (
        <span />
      ) : (
        <IconButton
          icon="undo"
          iconSize={12}
          className="size-6"
          label={t("Take back {name}", { name })}
          onClick={() => onKeep(0)}
        />
      )}
      <Slider
        className="col-span-3 -mt-1.5"
        label={name}
        valueText={text}
        min={of.min}
        max={of.max}
        step={of.step}
        value={value}
        onValueChange={onTry}
        onValueCommit={onKeep}
      />
    </div>
  );
}
