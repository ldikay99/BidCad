import { Field, FieldGroup, Radio, RadioGroup, RadioTile } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { readVars } from "../common/vars.ts";
import {
  isRelativeSize,
  POINT_MODES,
  type PointStyleValues,
  percentOf,
  pointStyleChanged,
  pointStyleFromVars,
  pointStyleParams,
  relativeSize,
} from "./model.ts";
import { PointGlyph } from "./PointGlyph.tsx";

async function loadPointStyle(session: EngineSession): Promise<PointStyleValues> {
  return pointStyleFromVars(await readVars(session, ["PDMODE", "PDSIZE"]));
}

/** Point Style: the look (PDMODE) and size (PDSIZE) of point objects. OK sends the `ddptype` command. */
export function PointStyleDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadPointStyle);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Point Style"),
        description: t("Choose how point objects look and how large they are."),
        onClose,
      }}
    >
      {(initial) => <PointStyleForm initial={initial} onClose={onClose} />}
    </Loaded>
  );
}

function PointStyleForm({ initial, onClose }: { initial: PointStyleValues; onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [values, setValues] = useState(initial);
  const [absolute, setAbsolute] = useState(!isRelativeSize(initial.size));
  const sizeId = useId();
  const percent = percentOf(values.size);
  const names = pointModeNames(t);

  return (
    <DialogFrame
      title={t("Point Style")}
      description={t("Choose how point objects look and how large they are.")}
      onClose={onClose}
      onApply={async () => {
        await session.runCommand("ddptype", pointStyleParams(values));
      }}
      unchanged={!pointStyleChanged(initial, values)}
      disabled={absolute && values.size <= 0}
    >
      <RadioGroup
        aria-label={t("Point styles")}
        value={String(values.mode)}
        onValueChange={(mode) => setValues((v) => ({ ...v, mode: Number(mode) }))}
        className="grid grid-cols-5 justify-items-center gap-2"
      >
        {POINT_MODES.map((mode) => (
          <RadioTile key={mode} value={String(mode)} aria-label={names[mode] ?? String(mode)}>
            <PointGlyph mode={mode} />
          </RadioTile>
        ))}
      </RadioGroup>
      <FieldGroup legend={t("Point size")}>
        <RadioGroup
          aria-label={t("Point size kind")}
          value={absolute ? "absolute" : "relative"}
          onValueChange={(kind) => {
            const next = kind === "absolute";
            setAbsolute(next);
            setValues((v) => ({
              ...v,
              size: next ? Math.max(percentOf(v.size) / 100, 0.01) : relativeSize(percentOf(v.size)),
            }));
          }}
        >
          <Radio value="relative">{t("Set size relative to screen")}</Radio>
          <Radio value="absolute">{t("Set size in absolute units")}</Radio>
        </RadioGroup>
        <Field label={absolute ? t("Point size in units") : t("Point size in % of screen")} htmlFor={sizeId}>
          <NumberInput
            id={sizeId}
            value={absolute ? values.size : percent}
            min={absolute ? Number.MIN_VALUE : 0}
            onValueChange={(n) => setValues((v) => ({ ...v, size: absolute ? n : relativeSize(n) }))}
          />
        </Field>
      </FieldGroup>
    </DialogFrame>
  );
}

/** The accessible names of the 20 styles (one literal `t()` call each). */
function pointModeNames(t: ReturnType<typeof useI18n>["t"]): Readonly<Record<number, string>> {
  return {
    0: t("Dot"),
    1: t("Nothing"),
    2: t("Plus"),
    3: t("Cross"),
    4: t("Vertical tick"),
    32: t("Circle with a dot"),
    33: t("Circle"),
    34: t("Circle with a plus"),
    35: t("Circle with a cross"),
    36: t("Circle with a vertical tick"),
    64: t("Square with a dot"),
    65: t("Square"),
    66: t("Square with a plus"),
    67: t("Square with a cross"),
    68: t("Square with a vertical tick"),
    96: t("Circle in a square with a dot"),
    97: t("Circle in a square"),
    98: t("Circle in a square with a plus"),
    99: t("Circle in a square with a cross"),
    100: t("Circle in a square with a vertical tick"),
  };
}
