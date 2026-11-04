import type { LinetypeInfo } from "@bidcad/engine-client";
import { Button, Field, Radio, RadioGroup } from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { useValueText } from "../../palettes/useValueText.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { readVars } from "../common/vars.ts";
import { LoadLinetypesDialog } from "../pickers/LoadLinetypesDialog.tsx";
import {
  isBuiltIn,
  type LinetypeValues,
  linetypeOperations,
  scalesFromVars,
  visibleLinetypes,
} from "./model.ts";

interface Data {
  linetypes: readonly LinetypeInfo[];
  values: LinetypeValues;
}

async function loadData(session: EngineSession): Promise<Data> {
  const tables = (await session.call("query.tables")).value;
  const scales = scalesFromVars(await readVars(session, ["LTSCALE", "CELTSCALE"]));
  return {
    linetypes: tables.linetypes,
    values: { current: tables.current.linetype, ...scales, deleted: [] },
  };
}

/**
 * Linetype Manager: the loaded linetypes, which one new objects use, the global and object scale
 * factors, deletion of unused linetypes (`purge`) and loading from the library.
 */
export function LinetypeManagerDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state, reload } = useEngineLoad(loadData);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Linetype Manager"),
        description: t("Load, delete and choose the linetypes of this drawing."),
        size: "lg",
        onClose,
      }}
    >
      {(data) => <LinetypeForm data={data} reload={reload} onClose={onClose} />}
    </Loaded>
  );
}

function LinetypeForm({ data, reload, onClose }: { data: Data; reload: () => void; onClose: () => void }) {
  const { t } = useI18n();
  const words = useValueText();
  const session = useEngineSession();
  const [values, setValues] = useState(data.values);
  const [chosen, setChosen] = useState(data.values.current);
  const [loading, setLoading] = useState(false);
  const ids = { global: useId(), object: useId() };
  const shown = visibleLinetypes(data.linetypes, values.deleted);
  const set = (patch: Partial<LinetypeValues>) => setValues((v) => ({ ...v, ...patch }));
  const ops = linetypeOperations(data.values, values);

  const apply = async () => {
    for (const op of ops) await session.runCommand(op.id, op.params);
    await session.refreshTables();
    if (values.deleted.length > 0) {
      // `purge` keeps what objects still use: say so instead of pretending it was deleted.
      const left = (await session.call("query.tables")).value.linetypes.map((l) => l.name.toLowerCase());
      const kept = values.deleted.filter((n) => left.includes(n.toLowerCase()));
      if (kept.length > 0)
        throw new Error(t("{names} is in use and cannot be deleted.", { names: kept.join(", ") }));
    }
  };

  return (
    <>
      <DialogFrame
        title={t("Linetype Manager")}
        description={t("Load, delete and choose the linetypes of this drawing.")}
        size="lg"
        bodyClassName="h-[420px] max-h-[75vh] px-5 py-4"
        onClose={onClose}
        onApply={apply}
        unchanged={ops.length === 0}
        disabled={values.globalScale <= 0 || values.objectScale <= 0}
        extraButtons={<Button onClick={() => setLoading(true)}>{t("Load…")}</Button>}
      >
        <div className="flex min-h-0 flex-1 flex-col gap-3">
          <RadioGroup
            aria-label={t("Loaded linetypes")}
            value={chosen}
            onValueChange={setChosen}
            className="min-h-0 flex-1 gap-0.5 overflow-auto rounded-bc border border-field-border bg-field p-2"
          >
            {shown.map((l) => (
              <span key={l.name} className="grid grid-cols-[minmax(120px,30%)_1fr] items-baseline gap-3">
                <span className="flex items-center gap-2">
                  <Radio value={l.name}>{words.engineName(l.name)}</Radio>
                  {l.name.toLowerCase() === values.current.toLowerCase() ? (
                    <span className="text-xs text-accent">{t("Current")}</span>
                  ) : null}
                </span>
                <span className="truncate text-xs text-text-dim">
                  {words.linetypeDescription(l.description)}
                </span>
              </span>
            ))}
          </RadioGroup>
          <div className="flex gap-2">
            <Button
              disabled={chosen.toLowerCase() === values.current.toLowerCase()}
              onClick={() => set({ current: chosen })}
            >
              {t("Make current")}
            </Button>
            <Button
              disabled={isBuiltIn(chosen) || chosen.toLowerCase() === values.current.toLowerCase()}
              onClick={() => {
                set({ deleted: [...values.deleted, chosen] });
                setChosen(values.current);
              }}
            >
              {t("Delete")}
            </Button>
          </div>
          <div className="grid grid-cols-2 gap-x-6 gap-y-1">
            <Field label={t("Global scale factor")} htmlFor={ids.global}>
              <NumberInput
                id={ids.global}
                value={values.globalScale}
                min={Number.MIN_VALUE}
                onValueChange={(globalScale) => set({ globalScale })}
              />
            </Field>
            <Field label={t("Current object scale")} htmlFor={ids.object}>
              <NumberInput
                id={ids.object}
                value={values.objectScale}
                min={Number.MIN_VALUE}
                onValueChange={(objectScale) => set({ objectScale })}
              />
            </Field>
          </div>
        </div>
      </DialogFrame>
      {loading ? <LoadLinetypesDialog onClose={() => setLoading(false)} onLoaded={reload} /> : null}
    </>
  );
}
