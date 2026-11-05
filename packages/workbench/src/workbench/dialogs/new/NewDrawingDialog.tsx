import { Field, FieldGroup, Input, Radio, RadioGroup, Select, type SelectOption } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { useFileActions } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import {
  DEFAULT_PAPER,
  initialValues,
  type NewDrawingValues,
  type NewUnits,
  PAPERS,
  scalesFor,
  setupFrom,
  validRatio,
} from "./model.ts";

/**
 * New Drawing: the units, the drawing scale and the paper of a new drawing, asked once. It opens with the
 * person's region and 1:1, so OK straight away gives the same drawing as the quick New (Alt+N), which
 * never asks. OK sends the `new` command with every choice, the paper included, so the drawing starts
 * with nothing to save; there is no Apply, as the dialog makes one drawing.
 */
export function NewDrawingDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const files = useFileActions();
  const [values, setValues] = useState<NewDrawingValues>(() => initialValues(files.locale));
  const ids = { scale: useId(), custom: useId(), paper: useId() };
  const set = (patch: Partial<NewDrawingValues>) => setValues((v) => ({ ...v, ...patch }));

  const custom = values.customScale.trim();
  const customInvalid = custom !== "" && !validRatio(custom);

  const chooseUnits = (units: NewUnits) => {
    // A scale of the other unit system's list (an architectural one) goes back to 1:1.
    const keep = scalesFor(units).includes(values.scale);
    set({ units, scale: keep ? values.scale : "1:1", paper: DEFAULT_PAPER });
  };

  const scaleOptions: SelectOption[] = scalesFor(values.units).map((s) => ({ value: s, label: s }));
  const paperOptions: SelectOption[] = [
    { value: DEFAULT_PAPER, label: t("Standard for the units") },
    ...PAPERS.filter((p) => p.units === values.units).map((p) => ({ value: p.value, label: p.label })),
  ];

  return (
    <DialogFrame
      title={t("New Drawing")}
      description={t("Choose the units, the scale and the paper of the new drawing.")}
      size="md"
      showApply={false}
      disabled={customInvalid}
      onClose={onClose}
      onApply={() => files.createDrawing(setupFrom(values))}
    >
      <FieldGroup legend={t("Units")}>
        <RadioGroup
          aria-label={t("Units")}
          value={values.units}
          onValueChange={(v) => chooseUnits(v === "imperial" ? "imperial" : "metric")}
        >
          <Radio value="metric">{t("Metric (millimeters)")}</Radio>
          <Radio value="imperial">{t("Imperial (inches)")}</Radio>
        </RadioGroup>
      </FieldGroup>
      <FieldGroup legend={t("Scale")}>
        <Field label={t("Drawing scale")} htmlFor={ids.scale}>
          <Select
            id={ids.scale}
            value={values.scale}
            onValueChange={(scale) => set({ scale })}
            options={scaleOptions}
          />
        </Field>
        <Field
          label={t("Other scale")}
          htmlFor={ids.custom}
          error={customInvalid ? t("Write a scale as two numbers, for example 1:75.") : null}
        >
          <Input
            id={ids.custom}
            value={values.customScale}
            placeholder={t("For example 1:75")}
            aria-invalid={customInvalid}
            spellCheck={false}
            onChange={(event) => set({ customScale: event.target.value })}
          />
        </Field>
      </FieldGroup>
      <FieldGroup legend={t("Sheets")}>
        <Field label={t("Paper size")} htmlFor={ids.paper}>
          <Select
            id={ids.paper}
            value={values.paper}
            onValueChange={(paper) => set({ paper })}
            options={paperOptions}
          />
        </Field>
      </FieldGroup>
    </DialogFrame>
  );
}
