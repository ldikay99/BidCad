// How to convert: few choices with good defaults.
import { Checkbox, Input, Radio, RadioGroup } from "@bidcad/ui-kit";
import { useId } from "react";
import { useI18n } from "../../i18n/index.ts";
import type { PdfSheet } from "./contract.ts";

export interface Settings {
  /** `auto` takes the scale written under each view. */
  readonly scaleMode: "auto" | "typed";
  readonly scale: string;
  /** Title block, notes, tables and legends do not come in. */
  readonly leaveOut: boolean;
}

/** A scale as feet and inches are written, the same in every language. */
const IMPERIAL = '1/4" = 1\'-0"';

export const DEFAULT_SETTINGS: Settings = { scaleMode: "auto", scale: "", leaveOut: true };

/** `1:50`, `1/4" = 1'-0"`, `1`: what the engine reads; only its shape is checked here. */
export function scaleLooksRight(text: string): boolean {
  return /^\s*(\d+(\.\d+)?|\d+\s*:\s*\d+|[\d\s/."'-]+=[\d\s/."'-]+)\s*$/.test(text);
}

export interface ImportOptionsProps {
  settings: Settings;
  onSettings: (settings: Settings) => void;
  /** The sheet in front, to say what is written on it. */
  sheet: PdfSheet | undefined;
}

export function ImportOptions({ settings, onSettings, sheet }: ImportOptionsProps) {
  const { t } = useI18n();
  const id = useId();
  const wrong = settings.scaleMode === "typed" && !scaleLooksRight(settings.scale);
  return (
    <div className="flex flex-col gap-4 p-3 text-ui">
      <fieldset className="m-0 flex flex-col gap-2 border-0 p-0">
        <legend className="mb-2 p-0 font-semibold">{t("Scale")}</legend>
        <RadioGroup
          value={settings.scaleMode}
          onValueChange={(value) =>
            onSettings({ ...settings, scaleMode: value === "typed" ? "typed" : "auto" })
          }
          aria-label={t("Scale")}
        >
          <Radio value="auto">{t("Automatic, as written under each view")}</Radio>
          <Radio value="typed">{t("The same for all views")}</Radio>
        </RadioGroup>
        {settings.scaleMode === "typed" ? (
          <>
            <Input
              aria-label={t("Scale for all views")}
              aria-invalid={wrong && settings.scale !== ""}
              aria-describedby={`${id}-scale`}
              placeholder={IMPERIAL}
              value={settings.scale}
              autoComplete="off"
              onChange={(event) => onSettings({ ...settings, scale: event.target.value })}
            />
            <p id={`${id}-scale`} className="m-0 text-xs text-text-dim">
              {t("Like {imperial}, {metric} or 50", { imperial: IMPERIAL, metric: "1:50" })}
            </p>
          </>
        ) : null}
      </fieldset>
      <div className="flex flex-col gap-1">
        <Checkbox
          checked={settings.leaveOut}
          onCheckedChange={(checked) => onSettings({ ...settings, leaveOut: checked === true })}
          aria-describedby={`${id}-leave`}
        >
          {t("Leave out title block and notes")}
        </Checkbox>
        <p id={`${id}-leave`} className="m-0 text-xs text-text-dim">
          {t("Tables and legends too, so that the plan comes in clean.")}
        </p>
      </div>
      {sheet === undefined ? null : (
        <dl className="m-0 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 border-t border-panel-border pt-3 text-xs">
          <dt className="text-text-dim">{t("Paper size")}</dt>
          <dd className="m-0">
            {sheet.paper ??
              t("{width} × {height} in", { width: inches(sheet.width), height: inches(sheet.height) })}
          </dd>
          <dt className="text-text-dim">{t("Scales written")}</dt>
          <dd className="m-0">{sheet.scales.length === 0 ? t("None found") : sheet.scales.join(", ")}</dd>
        </dl>
      )}
    </div>
  );
}

function inches(value: number): string {
  return String(Math.round(value * 10) / 10);
}
