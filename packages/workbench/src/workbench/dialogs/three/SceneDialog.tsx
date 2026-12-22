import type { JsonValue } from "@bidcad/engine-client";
import { Checkbox, Field, Select } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { materialNames } from "../../three/materialNames.ts";
import { materialsOf } from "../../three/materialsData.ts";
import { loadScene, type SceneSettings } from "../../three/queries.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";

async function load(session: EngineSession): Promise<{ settings: SceneSettings; materials: string[] }> {
  const [scene, materials] = await Promise.all([
    loadScene(session),
    session.runCommand("model3d.materials", {}),
  ]);
  return { settings: scene.settings, materials: materialsOf(materials).map((m) => m.name) };
}

/** North, ground, sun and sky of the drawing's scene. */
export function SceneDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(load);
  const title = t("Scene Settings");
  const description = t("North, ground and light of the 3D scene.");
  return (
    <Loaded state={state} frame={{ title, description, size: "sm", onClose }}>
      {(data) => <Form {...data} onClose={onClose} title={title} description={description} />}
    </Loaded>
  );
}

type NumberKey =
  | "north"
  | "azimuth"
  | "altitude"
  | "sunStrength"
  | "skyStrength"
  | "groundLevel"
  | "exposure";

function Form({
  settings,
  materials,
  onClose,
  title,
  description,
}: {
  settings: SceneSettings;
  materials: string[];
  onClose: () => void;
  title: string;
  description: string;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const [values, setValues] = useState(settings);
  const [applied, setApplied] = useState(settings);
  const id = useId();
  const change: { [key: string]: JsonValue } = Object.fromEntries(
    Object.entries(values).filter(([k, v]) => v !== applied[k as keyof SceneSettings]),
  );
  const apply = async () => {
    await session.runCommand("scene.settings", change);
    setApplied(values);
  };
  const set = (patch: Partial<SceneSettings>) => setValues((v) => ({ ...v, ...patch }));
  const number = (key: NumberKey, label: string, min?: number, max?: number) => (
    <Field label={label} htmlFor={`${id}-${key}`}>
      <NumberInput
        id={`${id}-${key}`}
        {...(min === undefined ? {} : { min })}
        {...(max === undefined ? {} : { max })}
        value={Math.round(values[key] * 1000) / 1000}
        onValueChange={(v) => set({ [key]: v })}
      />
    </Field>
  );
  return (
    <DialogFrame
      title={title}
      description={description}
      size="sm"
      onClose={onClose}
      onApply={apply}
      unchanged={Object.keys(change).length === 0}
    >
      {number("north", t("North angle (°)"), -360, 360)}
      <Checkbox checked={values.sun} onCheckedChange={(v) => set({ sun: v === true })}>
        {t("Sunlight")}
      </Checkbox>
      {number("azimuth", t("Sun direction (°)"), -360, 360)}
      {number("altitude", t("Sun height (°)"), -90, 90)}
      {number("sunStrength", t("Sun strength"), 0, 100)}
      {number("skyStrength", t("Sky brightness"), 0, 100)}
      {number("exposure", t("Exposure (stops)"), -20, 20)}
      <Checkbox checked={values.ground} onCheckedChange={(v) => set({ ground: v === true })}>
        {t("Ground")}
      </Checkbox>
      {number("groundLevel", t("Ground level (m)"), -100000, 100000)}
      <Field label={t("Ground material")}>
        <Select
          aria-label={t("Ground material")}
          value={values.groundMaterial}
          onValueChange={(groundMaterial) => set({ groundMaterial })}
          options={[...new Set([values.groundMaterial, ...materials])]
            .filter((m) => m !== "")
            .map((m) => ({ value: m, label: materialNames(t)[m] ?? m }))}
        />
      </Field>
    </DialogFrame>
  );
}
