import type { Movement3d } from "@bidcad/protocol";
import { Button, Checkbox, Field, Select, Slider } from "@bidcad/ui-kit";
import { useId } from "react";
import { useStore } from "zustand";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { movePrefsOf, SPEED, USUAL_MOVEMENT } from "./movePrefs.ts";

/** How fast and which way the hand moves the 3D view. */
export function MovementSettings({
  value,
  onChange,
}: {
  value: Movement3d;
  onChange: (value: Movement3d) => void;
}) {
  const { t, locale } = useI18n();
  const keys = useId();
  const percent = new Intl.NumberFormat(locale, { style: "percent" });
  const speeds = [
    ["turn", t("Turning")],
    ["slide", t("Sliding")],
    ["zoom", t("Coming closer")],
    ["look", t("Looking around")],
  ] as const;
  return (
    <div className="flex flex-col gap-2">
      {speeds.map(([key, label]) => (
        <div key={key} className="flex flex-col">
          <span className="flex justify-between text-xs text-text-dim">
            <span>{label}</span>
            <span>{percent.format(value[key])}</span>
          </span>
          <Slider
            label={label}
            min={SPEED.min}
            max={SPEED.max}
            step={0.05}
            value={value[key]}
            valueText={percent.format(value[key])}
            onValueChange={(v) => onChange({ ...value, [key]: Math.round(v * 100) / 100 })}
          />
        </div>
      ))}
      <Checkbox
        checked={value.wheelBack}
        onCheckedChange={(v) => onChange({ ...value, wheelBack: v === true })}
      >
        {t("Turn the wheel towards you to come closer")}
      </Checkbox>
      <Checkbox
        checked={value.lookBack}
        onCheckedChange={(v) => onChange({ ...value, lookBack: v === true })}
      >
        {t("Dragging turns your head, not the picture")}
      </Checkbox>
      <Field label={t("Q and E while walking")} htmlFor={keys}>
        <Select
          id={keys}
          value={value.sideKeys}
          options={[
            { value: "turn", label: t("Turn left and right") },
            { value: "rise", label: t("Fly down and up") },
          ]}
          onValueChange={(v) => onChange({ ...value, sideKeys: v === "rise" ? "rise" : "turn" })}
        />
      </Field>
      <Button onClick={() => onChange(USUAL_MOVEMENT)}>{t("As usual")}</Button>
    </div>
  );
}

/** The same for this workbench, at once. */
export function OwnMovementSettings() {
  const store = movePrefsOf(useEngineSession());
  const movement = useStore(store, (s) => s.movement);
  return <MovementSettings value={movement} onChange={(m) => store.setState({ movement: m })} />;
}
