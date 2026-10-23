import { Button, Field } from "@bidcad/ui-kit";
import { useId } from "react";
import { useI18n } from "../../../i18n/index.ts";
import { NumberInput } from "./NumberInput.tsx";
import type { PickedPoint, UsePick } from "./pick.tsx";

/**
 * A point as two fields, X and Y, with a button that hides the dialog and takes the point from a click
 * on the drawing (the engine's cursor: snapped and tracked like any point it asks for).
 */
export function PointFields({
  label,
  value,
  onChange,
  pick,
  message,
  disabled = false,
}: {
  /** The group's name, already translated ("Insertion point"). */
  label: string;
  value: PickedPoint;
  onChange: (point: PickedPoint) => void;
  pick: UsePick;
  /** What the pick bar says, already translated. */
  message: string;
  disabled?: boolean;
}) {
  const { t } = useI18n();
  const ids = { x: useId(), y: useId() };
  const choose = async () => {
    const outcome = await pick.start({ mode: "point", message });
    const point = outcome?.points[0];
    // Six decimals are what the fields show; a snapped point has no more than that.
    if (point !== undefined) onChange([Math.round(point[0] * 1e6) / 1e6, Math.round(point[1] * 1e6) / 1e6]);
  };
  return (
    <fieldset aria-label={label} className="m-0 flex min-w-0 flex-col gap-1 border-0 p-0">
      <Field label="X" htmlFor={ids.x}>
        <NumberInput
          id={ids.x}
          value={value[0]}
          disabled={disabled}
          onValueChange={(x) => onChange([x, value[1]])}
        />
      </Field>
      <Field label="Y" htmlFor={ids.y}>
        <NumberInput
          id={ids.y}
          value={value[1]}
          disabled={disabled}
          onValueChange={(y) => onChange([value[0], y])}
        />
      </Field>
      <Button disabled={disabled} onClick={() => void choose()}>
        {t("Pick point")}
      </Button>
    </fieldset>
  );
}
