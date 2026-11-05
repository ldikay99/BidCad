import {
  Button,
  Checkbox,
  Field,
  FieldGroup,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@bidcad/ui-kit";
import { useId, useState } from "react";
import { type EngineSession, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import type { JsonObject } from "../common/json.ts";
import { Loaded } from "../common/Loaded.tsx";
import { NumberInput } from "../common/NumberInput.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { useConstraintLabels } from "./labels.ts";
import {
  AUTO_TYPES,
  type AutoType,
  type ConstraintSettings,
  constraintsOf,
  deleteParams,
  isDimensional,
  reportFromEngine,
  settingsFromEngine,
  settingsParams,
  TOLERANCE_LIMITS,
} from "./model.ts";

async function loadSettings(session: EngineSession): Promise<ConstraintSettings> {
  return settingsFromEngine(await session.runCommand("constraintsettings", {}));
}

/**
 * Constraint Settings: whether constraints are inferred while drawing, the tolerances and types
 * AutoConstrain uses, and whether constraint bars and dynamic dimensions show; and the constraints of
 * the drawing (or of the selected objects) with their remaining freedom, each of which can be removed.
 */
export function ConstraintsDialog({ onClose, tab }: { onClose: () => void; tab?: string | undefined }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadSettings);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Constraint Settings"),
        description: t(
          "Choose how constraints are inferred and shown, and review the constraints of the drawing.",
        ),
        size: "lg",
        onClose,
      }}
    >
      {(settings) => <ConstraintsForm initial={settings} onClose={onClose} tab={tab} />}
    </Loaded>
  );
}

function ConstraintsForm({
  initial,
  onClose,
  tab,
}: {
  initial: ConstraintSettings;
  onClose: () => void;
  tab: string | undefined;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const labels = useConstraintLabels();
  const [saved, setSaved] = useState(initial);
  const [values, setValues] = useState(initial);
  const ids = { distance: useId(), angle: useId(), transparency: useId() };
  const set = (patch: Partial<ConstraintSettings>) => setValues((v) => ({ ...v, ...patch }));
  const params = settingsParams(saved, values);

  const apply = async () => {
    if (params === null) return;
    const fresh = settingsFromEngine(await session.runCommand("constraintsettings", params));
    setSaved(fresh);
    setValues(fresh);
  };

  const toggleType = (type: AutoType, on: boolean) =>
    set({ autoTypes: on ? [...values.autoTypes, type] : values.autoTypes.filter((x) => x !== type) });

  return (
    <DialogFrame
      title={t("Constraint Settings")}
      description={t(
        "Choose how constraints are inferred and shown, and review the constraints of the drawing.",
      )}
      size="lg"
      bodyClassName="h-[480px] max-h-[80vh] px-5 py-4"
      onClose={onClose}
      onApply={apply}
      unchanged={params === null}
    >
      <Tabs
        defaultValue={tab === "constraints" ? "constraints" : "settings"}
        className="flex min-h-0 flex-1 flex-col"
      >
        <TabsList>
          <TabsTrigger value="settings">{t("Settings")}</TabsTrigger>
          <TabsTrigger value="constraints">{t("Constraints")}</TabsTrigger>
        </TabsList>
        <TabsContent value="settings" className="min-h-0 flex-1 overflow-auto pt-3">
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <FieldGroup legend={t("Inference")}>
              <Checkbox checked={values.infer} onCheckedChange={(c) => set({ infer: c === true })}>
                {t("Infer constraints while drawing")}
              </Checkbox>
              <Field label={t("Distance tolerance")} htmlFor={ids.distance}>
                <NumberInput
                  id={ids.distance}
                  value={values.distanceTolerance}
                  min={TOLERANCE_LIMITS.distance.min}
                  max={TOLERANCE_LIMITS.distance.max}
                  onValueChange={(distanceTolerance) => set({ distanceTolerance })}
                />
              </Field>
              <Field label={t("Angle tolerance (degrees)")} htmlFor={ids.angle}>
                <NumberInput
                  id={ids.angle}
                  value={values.angleTolerance}
                  min={TOLERANCE_LIMITS.angle.min}
                  max={TOLERANCE_LIMITS.angle.max}
                  onValueChange={(angleTolerance) => set({ angleTolerance })}
                />
              </Field>
            </FieldGroup>
            <FieldGroup legend={t("Display")}>
              <Checkbox
                checked={values.barsVisible}
                onCheckedChange={(c) => set({ barsVisible: c === true })}
              >
                {t("Show constraint bars")}
              </Checkbox>
              <Checkbox
                checked={values.dimsVisible}
                onCheckedChange={(c) => set({ dimsVisible: c === true })}
              >
                {t("Show dynamic dimensions")}
              </Checkbox>
              <Field label={t("Bar transparency (%)")} htmlFor={ids.transparency}>
                <NumberInput
                  id={ids.transparency}
                  integer
                  value={values.barTransparency}
                  min={TOLERANCE_LIMITS.transparency.min}
                  max={TOLERANCE_LIMITS.transparency.max}
                  onValueChange={(barTransparency) => set({ barTransparency })}
                />
              </Field>
            </FieldGroup>
          </div>
          <FieldGroup legend={t("AutoConstrain applies")} className="mt-3">
            <div className="grid grid-cols-2 gap-x-4 gap-y-1 sm:grid-cols-3">
              {AUTO_TYPES.map((type) => (
                <Checkbox
                  key={type}
                  checked={values.autoTypes.includes(type)}
                  onCheckedChange={(c) => toggleType(type, c === true)}
                >
                  {labels.geometric(type)}
                </Checkbox>
              ))}
            </div>
          </FieldGroup>
        </TabsContent>
        <TabsContent value="constraints" className="flex min-h-0 flex-1 flex-col pt-3">
          <ConstraintList />
        </TabsContent>
      </Tabs>
    </DialogFrame>
  );
}

/** The constraints of the drawing, or of the selection: each removable at once, as its own command. */
function ConstraintList() {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const labels = useConstraintLabels();
  const selection = useEngineState((s) => s.selection);
  const [onlySelected, setOnlySelected] = useState(selection.length > 0);
  const [epoch, setEpoch] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const { state } = useEngineLoad(loadReport, epoch);

  const run = async (id: string, params: JsonObject) => {
    try {
      await session.runCommand(id, params);
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
    setEpoch((n) => n + 1);
  };

  if (state.status !== "ready") {
    return state.status === "loading" ? (
      <p role="status" className="text-text-dim">
        {t("Loading…")}
      </p>
    ) : (
      <p role="alert" className="text-danger">
        {state.message}
      </p>
    );
  }
  const rows = constraintsOf(state.data.constraints, onlySelected && selection.length > 0 ? selection : null);
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2">
      <div className="flex flex-wrap items-center gap-3">
        <Checkbox
          checked={onlySelected}
          disabled={selection.length === 0}
          onCheckedChange={(c) => setOnlySelected(c === true)}
        >
          {t("Only the selected objects")}
        </Checkbox>
        <span role="status" className="text-ui text-text-dim">
          {tp("{n} constraint|{n} constraints", rows.length)}
        </span>
        <span className="ms-auto flex gap-2">
          <Button
            disabled={selection.length === 0}
            onClick={() => void run("autoconstrain", { handles: [...selection] })}
          >
            {t("AutoConstrain selection")}
          </Button>
          <Button
            disabled={rows.length === 0}
            onClick={() => void run("delconstraint", deleteParams(rows.map((r) => r.id)))}
          >
            {t("Delete shown")}
          </Button>
        </span>
      </div>
      <div className="min-h-0 flex-1 overflow-auto rounded-bc border border-field-border bg-field">
        {rows.length === 0 ? (
          <p role="status" className="p-3 text-text-dim">
            {t("No constraints here.")}
          </p>
        ) : (
          <table aria-label={t("Constraints")} className="w-full border-collapse text-ui">
            <thead className="sticky top-0 bg-chrome-alt text-xs text-text-dim">
              <tr>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Type")}
                </th>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Objects")}
                </th>
                <th scope="col" className="px-2 py-1 text-start font-semibold">
                  {t("Value")}
                </th>
                <td className="w-20" />
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => {
                const kind = labels.kind(row.kind);
                return (
                  <tr key={row.id} className="border-t border-panel-border">
                    <th scope="row" className="px-2 py-1 text-start font-normal">
                      {kind}
                    </th>
                    <td className="px-2 py-1 font-mono text-xs">{row.handles.join(", ")}</td>
                    <td className="px-2 py-1 font-mono">
                      {isDimensional(row.kind) ? `${row.name} = ${row.expr}` : ""}
                    </td>
                    <td className="px-2 py-1 text-end">
                      <Button
                        aria-label={t("Delete the {kind} constraint {id}", { kind, id: row.id })}
                        onClick={() => void run("delconstraint", deleteParams([row.id]))}
                      >
                        {t("Delete")}
                      </Button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
      {state.data.freedom === "" ? null : <p className="text-xs text-text-dim">{state.data.freedom}</p>}
      {state.data.satisfied ? null : (
        <p role="alert" className="text-xs text-danger">
          {t("Some constraints are not satisfied.")}
        </p>
      )}
      {error === null ? null : (
        <p role="alert" className="text-ui text-danger">
          {error}
        </p>
      )}
    </div>
  );
}

async function loadReport(session: EngineSession, _epoch: number) {
  return reportFromEngine(await session.runCommand("constraints.inspect", {}));
}
