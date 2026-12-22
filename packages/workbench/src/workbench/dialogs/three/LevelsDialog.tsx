import { Button, Checkbox, IconButton, Input, Radio, RadioGroup } from "@bidcad/ui-kit";
import { useState } from "react";
import type { EngineSession } from "../../../engine/index.ts";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { lengthText, metres, units } from "../../three/lengths.ts";
import { type Level, type Levels, loadLevels, loadScene } from "../../three/queries.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";

async function load(session: EngineSession): Promise<Levels & { metresPerUnit: number }> {
  const [levels, scene] = await Promise.all([loadLevels(session), loadScene(session)]);
  return { ...levels, metresPerUnit: scene.metresPerUnit };
}

interface Edit {
  name: string;
  /** Metres. */
  elevation: number;
  height: number;
}

/** The storeys of the building: their floor elevations and heights, and the one new objects stand on. */
export function LevelsDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state, reload } = useEngineLoad(load);
  const title = t("Building Levels");
  const description = t("The floors of the building.");
  return (
    <Loaded state={state} frame={{ title, description, size: "md", onClose }}>
      {(data) => (
        // A fresh form after every change to the list.
        <Form
          key={data.levels.map((l) => `${l.name}:${l.elevation}:${l.height}`).join("|")}
          data={data}
          onClose={onClose}
          reload={reload}
          title={title}
          description={description}
        />
      )}
    </Loaded>
  );
}

function Form({
  data,
  onClose,
  reload,
  title,
  description,
}: {
  data: Levels & { metresPerUnit: number };
  onClose: () => void;
  reload: () => void;
  title: string;
  description: string;
}) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const mpu = data.metresPerUnit;
  const fromLevel = (l: Level): Edit => ({
    name: l.name,
    elevation: Math.round(metres(l.elevation, mpu) * 1000) / 1000,
    height: Math.round(metres(l.height ?? 0, mpu) * 1000) / 1000,
  });
  const [edits, setEdits] = useState<readonly Edit[]>(() => data.levels.map(fromLevel));
  const [current, setCurrent] = useState(data.current);
  const [move, setMove] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const changed = (i: number) => {
    const before = data.levels[i];
    const after = edits[i];
    return (
      before !== undefined &&
      after !== undefined &&
      JSON.stringify(fromLevel(before)) !== JSON.stringify(after)
    );
  };
  const unchanged = current === data.current && !edits.some((_, i) => changed(i));

  const apply = async () => {
    for (const [i, edit] of edits.entries()) {
      const before = data.levels[i];
      if (before === undefined || !changed(i)) continue;
      await session.runCommand("level.edit", {
        name: before.name,
        ...(edit.name.trim() !== before.name ? { rename: edit.name.trim() } : {}),
        elevation: units(edit.elevation, mpu),
        height: units(edit.height, mpu),
        moveObjects: move,
      });
    }
    const chosen = edits[data.levels.findIndex((l) => l.name === current)]?.name.trim() ?? "";
    if (current !== data.current || chosen !== current) await session.runCommand("level", { name: chosen });
    reload();
  };
  const run = async (command: string, params: { name?: string }) => {
    setError(null);
    try {
      await session.runCommand(command, params);
      reload();
    } catch (e) {
      setError(errorText(e));
    }
  };
  const set = (i: number, patch: Partial<Edit>) =>
    setEdits((all) => all.map((e, k) => (k === i ? { ...e, ...patch } : e)));

  return (
    <DialogFrame
      title={title}
      description={description}
      size="md"
      onClose={onClose}
      onApply={apply}
      unchanged={unchanged}
      extraButtons={<Button onClick={() => void run("level.new", {})}>{t("Add level")}</Button>}
    >
      {data.levels.length === 0 ? (
        <p role="status" className="text-text-dim">
          {t("There are no levels yet. Add one, or build the model from a plan.")}
        </p>
      ) : (
        <RadioGroup aria-label={t("Level for new objects")} value={current} onValueChange={setCurrent}>
          <table className="w-full border-collapse text-start">
            <thead className="text-xs text-text-dim">
              <tr>
                <th scope="col" className="w-8 p-1 text-start font-semibold sm:w-auto">
                  <span className="sr-only sm:not-sr-only">{t("Current")}</span>
                </th>
                <th scope="col" className="p-1 text-start font-semibold">
                  {t("Name")}
                </th>
                <th scope="col" className="p-1 text-start font-semibold">
                  {t("Floor (m)")}
                </th>
                <th scope="col" className="p-1 text-start font-semibold">
                  {t("Height (m)")}
                </th>
                <th scope="col">
                  <span className="sr-only">{t("Delete")}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {data.levels.map((level, i) => (
                <tr key={level.name}>
                  <td className="p-1">
                    <Radio value={level.name} aria-label={t("Current: {name}", { name: level.name })}>
                      <span className="sr-only">{level.name}</span>
                    </Radio>
                  </td>
                  <td className="min-w-24 p-1">
                    <Input
                      aria-label={t("Name of {name}", { name: level.name })}
                      value={edits[i]?.name ?? ""}
                      onChange={(e) => set(i, { name: e.target.value })}
                    />
                  </td>
                  <td className="w-20 p-1 sm:w-24">
                    <NumberInput
                      aria-label={t("Floor of {name} (m)", { name: level.name })}
                      value={edits[i]?.elevation ?? 0}
                      onValueChange={(elevation) => set(i, { elevation })}
                    />
                  </td>
                  <td className="w-20 p-1 sm:w-24">
                    <NumberInput
                      aria-label={t("Height of {name} (m)", { name: level.name })}
                      min={0.01}
                      value={edits[i]?.height ?? 1}
                      onValueChange={(height) => set(i, { height })}
                    />
                  </td>
                  <td className="p-1">
                    <IconButton
                      icon="erase"
                      label={t("Delete {name}", { name: level.name })}
                      onClick={() => void run("level.delete", { name: level.name })}
                    />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </RadioGroup>
      )}
      <Checkbox checked={move} onCheckedChange={(v) => setMove(v === true)}>
        {t("Move a level's objects with it")}
      </Checkbox>
      {data.levels.length > 1 ? (
        <p className="text-xs text-text-dim">
          {t("Top floor at {m} m", { m: lengthText(data.levels.at(-1)?.elevation ?? 0, mpu, locale) })}
        </p>
      ) : null}
      {error === null ? null : (
        <p role="alert" className="text-danger">
          {error}
        </p>
      )}
    </DialogFrame>
  );
}
