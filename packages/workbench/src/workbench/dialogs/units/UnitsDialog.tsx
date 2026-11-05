import { Checkbox, Field, FieldGroup, Select, type SelectOption } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { useRefreshDrawingUnits } from "../../units/DrawingUnits.tsx";
import {
  anglePrecisionSamples,
  formatAngle,
  formatLength,
  lengthPrecisionSamples,
} from "../../units/format.ts";
import { localizeDecimals } from "../../units/locale.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { Loaded } from "../common/Loaded.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { readVars } from "../common/vars.ts";
import {
  angleDirectionParams,
  UNIT_VARS,
  type UnitsValues,
  unitsChanged,
  unitsFromVars,
  unitsParams,
} from "./model.ts";
import { useUnitLabels } from "./useUnitLabels.ts";

async function loadUnits(session: EngineSession): Promise<UnitsValues> {
  return unitsFromVars(await readVars(session, UNIT_VARS));
}

/**
 * Drawing Units: how lengths and angles are measured and shown, with a preview. OK sends the `units`
 * command (and the angle direction through `setvar`); the status bar follows once the engine answers.
 */
export function UnitsDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadUnits);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Drawing Units"),
        description: t("Set how lengths and angles are measured and shown in this drawing."),
        onClose,
      }}
    >
      {(initial) => <UnitsForm initial={initial} onClose={onClose} />}
    </Loaded>
  );
}

function UnitsForm({ initial, onClose }: { initial: UnitsValues; onClose: () => void }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const refreshUnits = useRefreshDrawingUnits();
  const labels = useUnitLabels();
  const [values, setValues] = useState(initial);
  const ids = {
    lengthType: useId(),
    lengthPrecision: useId(),
    angleType: useId(),
    anglePrecision: useId(),
    insertion: useId(),
  };
  const set = (patch: Partial<UnitsValues>) => setValues((v) => ({ ...v, ...patch }));

  const precisionOptions = (samples: readonly string[]): SelectOption[] =>
    samples.map((sample, index) => ({ value: String(index), label: localizeDecimals(sample, locale) }));

  const apply = async () => {
    await session.runCommand("units", unitsParams(values));
    const direction = angleDirectionParams(initial, values);
    if (direction !== null) await session.runCommand("setvar", direction);
    await refreshUnits();
    // The Properties palette shows the insertion units: tell it the drawing changed (QA1-012).
    await session.refreshTables();
  };

  const sampleLength = localizeDecimals(formatLength(1.5, values.lengthType, values.lengthPrecision), locale);
  const sampleAngle = localizeDecimals(formatAngle(45, values.angleType, values.anglePrecision), locale);

  return (
    <DialogFrame
      title={t("Drawing Units")}
      description={t("Set how lengths and angles are measured and shown in this drawing.")}
      size="lg"
      onClose={onClose}
      onApply={apply}
      unchanged={!unitsChanged(initial, values)}
    >
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <FieldGroup legend={t("Length")}>
          <Field label={t("Type")} htmlFor={ids.lengthType}>
            <Select
              id={ids.lengthType}
              value={String(values.lengthType)}
              onValueChange={(v) => set({ lengthType: Number(v) })}
              options={labels.lengthTypes}
            />
          </Field>
          <Field label={t("Precision")} htmlFor={ids.lengthPrecision}>
            <Select
              id={ids.lengthPrecision}
              value={String(values.lengthPrecision)}
              onValueChange={(v) => set({ lengthPrecision: Number(v) })}
              options={precisionOptions(lengthPrecisionSamples(values.lengthType))}
            />
          </Field>
        </FieldGroup>
        <FieldGroup legend={t("Angle")}>
          <Field label={t("Type")} htmlFor={ids.angleType}>
            <Select
              id={ids.angleType}
              value={String(values.angleType)}
              onValueChange={(v) => set({ angleType: Number(v) })}
              options={labels.angleTypes}
            />
          </Field>
          <Field label={t("Precision")} htmlFor={ids.anglePrecision}>
            <Select
              id={ids.anglePrecision}
              value={String(values.anglePrecision)}
              onValueChange={(v) => set({ anglePrecision: Number(v) })}
              options={precisionOptions(anglePrecisionSamples(values.angleType))}
            />
          </Field>
          <Checkbox checked={values.clockwise} onCheckedChange={(c) => set({ clockwise: c === true })}>
            {t("Clockwise")}
          </Checkbox>
        </FieldGroup>
      </div>
      <FieldGroup legend={t("Insertion scale")}>
        <Field label={t("Units to scale inserted content")} htmlFor={ids.insertion}>
          <Select
            id={ids.insertion}
            value={String(values.insertionUnits)}
            onValueChange={(v) => set({ insertionUnits: Number(v) })}
            options={labels.insertionUnits}
          />
        </Field>
      </FieldGroup>
      <FieldGroup legend={t("Sample output")}>
        <output aria-label={t("Sample output")} className="flex flex-col font-mono text-ui text-text">
          <span>{sampleLength}</span>
          <span>{sampleAngle}</span>
        </output>
      </FieldGroup>
    </DialogFrame>
  );
}
