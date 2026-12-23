import type { JsonValue } from "@bidcad/protocol";
import { Button, Checkbox, Field, Select } from "@bidcad/ui-kit";
import { type ReactNode, useId, useState } from "react";
import { pushHistory, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { asObject, str } from "../dialogs/common/json.ts";
import { OptionalNumberInput } from "../dialogs/common/OptionalNumberInput.tsx";
import { useEngineLoad } from "../dialogs/common/useEngineLoad.ts";
import { is3d, show3d } from "./actions.ts";
import {
  conflictsOf,
  DEFAULT_CHOICES,
  loadPreview,
  type PlanChoices,
  type PlanConflict,
  type PlanPreview,
  planParams,
} from "./fromPlanData.ts";
import { ModelUpdate } from "./ModelUpdate.tsx";
import { Panel3d } from "./PanelFrame3d.tsx";
import { usePlanStatus } from "./planStatus.ts";
import { shownSplit } from "./split.ts";
import { showArea } from "./storeys/actions.ts";
import { buildingOf, takeCheck, useBuildingCheck } from "./storeys/building.ts";
import { checkOf, hasFindings, type Question } from "./storeys/data.ts";
import { useLengths } from "./storeys/lengths.ts";
import { Questions } from "./storeys/Questions.tsx";
import { wordsFor } from "./storeys/words.ts";

const ITEM =
  "block w-full rounded-sm px-1 py-0.5 text-start hover:bg-control-hover focus-visible:bg-control-hover";

function Section({ title, count, children }: { title: string; count?: number; children: ReactNode }) {
  const id = useId();
  return (
    <section aria-labelledby={id} className="flex flex-col gap-1">
      <h3 id={id} className="text-xs font-semibold text-text-dim">
        {count === undefined ? title : `${title} (${count})`}
      </h3>
      {children}
    </section>
  );
}

/** What was found in the plan, with the things to look at; clicking one shows it in the drawing. */
function Found({ preview }: { preview: PlanPreview }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 1 });
  const count = (...keys: string[]) => keys.reduce((n, k) => n + (preview.counts[k] ?? 0), 0);
  const main = ["walls", "doors", "sliding doors", "garage doors", "windows"];
  const others = Object.entries(preview.counts).filter(([k, v]) => !main.includes(k) && v > 0);
  const show = async (handles: readonly string[], at?: readonly [number, number]) => {
    // These are lines of the plan: they are looked at in the 2D drawing.
    const state = session.store.getState();
    if (is3d(state) && shownSplit(state) === null) await show3d(session, false);
    if (handles.length > 0) {
      await session.send("selection.set", { handles: [...handles] });
      await session.executeCommand("zoom", { mode: "object", handles: [...handles] });
    } else if (at !== undefined) {
      await session.executeCommand("zoom", {
        mode: "center",
        center: [at[0], at[1]],
        height: 6 / preview.metresPerUnit,
      });
    }
  };
  return (
    <>
      <dl className="grid grid-cols-4 gap-1 text-center">
        {(
          [
            [t("Walls"), count("walls")],
            [t("Doors"), count("doors", "sliding doors", "garage doors")],
            [t("Windows"), count("windows")],
            [t("Rooms"), preview.rooms.length],
          ] as const
        ).map(([label, n]) => (
          <div key={label} className="rounded-bc border border-panel-border py-1">
            <dt className="text-xs text-text-dim">{label}</dt>
            <dd className="m-0 text-base font-semibold">{number.format(n)}</dd>
          </div>
        ))}
      </dl>
      {preview.rooms.length === 0 ? null : (
        <Section title={t("Rooms")} count={preview.rooms.length}>
          <ul className="max-h-40 overflow-auto">
            {preview.rooms.map((r, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: rooms have no identity of their own.
              <li key={i}>
                <button
                  type="button"
                  className={`${ITEM} flex justify-between gap-2`}
                  onClick={() => void show([], r.at)}
                >
                  <span className="truncate">{r.name || t("Room")}</span>
                  <span className="shrink-0 text-text-dim">
                    {t("{area} m²", { area: number.format(r.area) })}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </Section>
      )}
      {others.length === 0 ? null : (
        <Section title={t("Also added")}>
          <p className="text-text-dim">{others.map(([k, v]) => `${k} (${v})`).join(", ")}</p>
        </Section>
      )}
      {preview.warnings.length === 0 ? null : (
        <Section title={t("Warnings")} count={preview.warnings.length}>
          <ul className="list-disc ps-4 text-warn">
            {preview.warnings.map((w) => (
              <li key={w}>{w}</li>
            ))}
          </ul>
        </Section>
      )}
      {preview.doubtful.length === 0 ? null : (
        <Section title={t("Please check these")} count={preview.doubtful.length}>
          <ul className="max-h-40 overflow-auto">
            {preview.doubtful.map((d, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: a guess has no identity of its own.
              <li key={i}>
                <button type="button" className={ITEM} onClick={() => void show(d.sources, d.at)}>
                  <span className="block truncate">{d.name}</span>
                  {d.doubt === "" ? null : <span className="block text-xs text-text-dim">{d.doubt}</span>}
                </button>
              </li>
            ))}
          </ul>
        </Section>
      )}
      {preview.leftOut.length === 0 ? null : (
        <Section title={t("Left out")} count={preview.leftOut.length + preview.leftOutMore}>
          <ul className="max-h-40 overflow-auto">
            {preview.leftOut.map((l, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: one object can be listed for two reasons.
              <li key={i}>
                <button type="button" className={ITEM} onClick={() => void show([l.handle])}>
                  <span className="block truncate">{l.what}</span>
                  <span className="block text-xs text-text-dim">{l.reason}</span>
                </button>
              </li>
            ))}
          </ul>
        </Section>
      )}
      {preview.assumptions.length === 0 ? null : (
        <Section title={t("Assumed")}>
          <ul className="list-disc ps-4 text-text-dim">
            {preview.assumptions.map((a) => (
              <li key={a}>{a}</li>
            ))}
          </ul>
        </Section>
      )}
    </>
  );
}

/**
 * The floor plan of the drawing becomes a furnished 3D model: what was found is shown first, a few
 * choices can be changed, and one button builds it and shows it.
 */
export default function FromPlanPanel() {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const len = useLengths();
  const words = wordsFor({ t, tp }, len);
  const selection = useEngineState((s) => s.selection);
  const [choices, setChoices] = useState<PlanChoices>(DEFAULT_CHOICES);
  // Clicking a finding selects it: the choice of "only the selected objects" keeps the first selection.
  const [chosenObjects] = useState(selection);
  const params = JSON.stringify(planParams(choices, chosenObjects));
  const { state, reload } = useEngineLoad(loadPreview, params);
  const [working, setWorking] = useState<"create" | "update" | "answer" | null>(null);
  const busy = working !== null;
  const [error, setError] = useState<string | null>(null);
  const { status, refresh } = usePlanStatus(true);
  const [conflicts, setConflicts] = useState<readonly PlanConflict[]>([]);
  const heightId = useId();
  const change = (patch: Partial<PlanChoices>) => {
    setChoices((c) => ({ ...c, ...patch }));
    setError(null);
  };
  const preview = state.status === "ready" ? state.data : null;
  const walls = preview?.counts.walls ?? 0;
  const questions = preview?.questions ?? [];
  const { check } = useBuildingCheck(status?.model === true);

  /** What is decided about the storeys is kept in the drawing, and the plan is looked at again. */
  const decide = async (decided: { [key: string]: JsonValue }) => {
    setWorking("answer");
    setError(null);
    try {
      await session.runCommand("model3d.storeys.propose", {
        ...planParams(choices, chosenObjects),
        ...decided,
      });
      reload();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setWorking(null);
    }
  };
  const openStoreys = (tab: "storeys" | "checks") => {
    buildingOf(session).setState({ tab });
    session.three.setState({ panel: "storeys" });
  };
  const showQuestion = async (q: Question) => {
    if (q.area === null) return;
    const state = session.store.getState();
    if (is3d(state) && shownSplit(state) === null) await show3d(session, false);
    await showArea(session, q.area);
  };

  /** The model follows the plan, now or from here on; the panel stays to say how it went. */
  const bringUp = async (id: string, params: JsonValue) => {
    setWorking("update");
    setError(null);
    try {
      const answer = await session.runCommand(id, params);
      setConflicts(conflictsOf(answer));
      if (hasFindings(answer)) takeCheck(session, checkOf(answer));
      pushHistory(session.store, [{ text: str(asObject(answer).message), kind: "engine" }]);
      await refresh();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setWorking(null);
    }
  };
  const showConflict = async (c: PlanConflict) => {
    const handles = c.handle === "" ? [...c.sources] : [c.handle];
    if (handles.length === 0) return;
    await session.send("selection.set", { handles });
    if (is3d(session.store.getState())) await session.executeCommand("view3d.fit", { handles });
    else await session.executeCommand("zoom", { mode: "object", handles });
  };

  const create = async () => {
    setWorking("create");
    setError(null);
    const before = is3d(session.store.getState());
    const execute = (id: string, params: JsonValue) => session.call("cmd.execute", { id, params });
    try {
      // Sent together: the plan, with the symbols of everything new, is not drawn once more in between.
      const [made] = await session.together(() =>
        Promise.all([
          execute("model3d.fromplan", planParams(choices, chosenObjects)),
          session.send("selection.set", { handles: [] }),
          // The plan may stay beside it.
          before ? null : execute("view3d", { on: true }),
          execute("view3d.standard", { view: "southWest", parallel: false }),
          execute("view3d.fit", {}),
        ]),
      );
      const answer = asObject(made.value);
      pushHistory(session.store, [{ text: str(answer.message), kind: "engine" }]);
      // Nothing that is wrong with the building goes unsaid.
      const found = checkOf(made.value);
      takeCheck(session, found);
      if (found.findings.length > 0) openStoreys("checks");
      else session.three.setState({ panel: null });
    } catch (e) {
      setError(errorText(e));
      if (!before) await show3d(session, false);
    } finally {
      setWorking(null);
    }
  };

  return (
    <Panel3d
      title={t("3D from Plan")}
      wide
      footer={
        <div className="flex flex-col gap-1">
          {error === null ? null : (
            <p role="alert" className="text-xs text-danger">
              {error}
            </p>
          )}
          {preview !== null && preview.existing > 0 ? (
            <p className="text-xs text-text-dim">
              {status?.model === true
                ? t(
                    "Create makes the whole model again: changes made to it by hand are lost. What you added yourself stays.",
                  )
                : t("Objects made from the plan before are replaced; what you added yourself stays.")}
            </p>
          ) : null}
          {questions.length === 0 ? null : (
            <p className="text-xs text-warn">
              {t("Answer the questions about the storeys first. Nothing is built meanwhile.")}
            </p>
          )}
          <div className="flex flex-wrap justify-end gap-2">
            {status?.model === true ? (
              <Button
                variant="primary"
                disabled={busy || status.problem !== "" || (status.known && !status.behind)}
                onClick={() => void bringUp("model3d.update", {})}
              >
                {t("Update 3D model")}
              </Button>
            ) : null}
            <Button
              variant={status?.model === true ? "default" : "primary"}
              disabled={busy || walls === 0 || questions.length > 0}
              onClick={() => void create()}
            >
              {working === "create" ? t("Creating…") : t("Create 3D model")}
            </Button>
            <Button onClick={() => session.three.setState({ panel: null })}>{t("Cancel")}</Button>
          </div>
        </div>
      }
    >
      <div className="flex flex-col gap-3 p-3">
        <p className="text-text-dim">
          {t("Builds walls, doors, windows, floors and furniture from the drawing.")}
        </p>
        <Questions
          questions={questions}
          words={words}
          len={len}
          busy={busy}
          onAnswer={(id, value) => void decide({ answers: { [id]: value } })}
          onAcceptAll={() => void decide({ accept: true })}
          onShow={(q) => void showQuestion(q)}
        />
        {preview === null || preview.storeys === 0 ? null : (
          <div className="flex flex-wrap items-center justify-between gap-2">
            <p>{tp("{n} storey|{n} storeys", preview.storeys)}</p>
            <Button onClick={() => openStoreys("storeys")}>{t("Storeys…")}</Button>
          </div>
        )}
        {check === null || check.findings.length === 0 ? null : (
          <div className="flex flex-wrap items-center justify-between gap-2 rounded-bc border border-warn/60 p-2">
            <p role="status">
              {tp(
                "{n} thing to look at in the building|{n} things to look at in the building",
                check.findings.length + check.more,
              )}
            </p>
            <Button onClick={() => openStoreys("checks")}>{t("See them")}</Button>
          </div>
        )}
        {status?.model === true ? (
          <ModelUpdate
            status={status}
            conflicts={conflicts}
            busy={busy}
            onFollow={(on) => void bringUp("model3d.follow", { on })}
            onShow={(c) => void showConflict(c)}
          />
        ) : null}
        <details className="rounded-bc border border-panel-border px-2 py-1">
          <summary className="cursor-default font-semibold">{t("Choices")}</summary>
          <div className="flex flex-col gap-2 py-2">
            {chosenObjects.length === 0 ? null : (
              <Checkbox
                checked={choices.onlySelection}
                onCheckedChange={(v) => change({ onlySelection: v === true })}
              >
                {tp("Only the {n} selected object|Only the {n} selected objects", chosenObjects.length)}
              </Checkbox>
            )}
            <Field label={t("Wall height (m)")} htmlFor={heightId}>
              <OptionalNumberInput
                id={heightId}
                min={0}
                placeholder={t("Automatic")}
                value={choices.wallHeight}
                onValueChange={(wallHeight) => change({ wallHeight })}
              />
            </Field>
            <Field label={t("Roof")}>
              <Select
                aria-label={t("Roof")}
                value={choices.roof}
                onValueChange={(roof) => change({ roof: roof as PlanChoices["roof"] })}
                options={[
                  { value: "auto", label: t("Automatic") },
                  { value: "flat", label: t("Flat") },
                  { value: "gable", label: t("Gable") },
                  { value: "hip", label: t("Hip") },
                  { value: "none", label: t("No roof") },
                ]}
              />
            </Field>
            {(
              [
                ["furniture", t("Furniture")],
                ["lamps", t("Lamps")],
                ["ceilings", t("Ceilings")],
                ["services", t("Pipes, ducts and wiring")],
              ] as const
            ).map(([key, label]) => (
              <Checkbox
                key={key}
                checked={choices[key]}
                onCheckedChange={(v) => change({ [key]: v === true })}
              >
                {label}
              </Checkbox>
            ))}
          </div>
        </details>
        {preview !== null && preview.plans.length > 1 ? (
          <Section title={t("Plans in the drawing")}>
            {preview.plans.map((plan, i) => {
              const chosen = choices.plans ?? preview.plans.map((_, k) => k);
              return (
                <Checkbox
                  // biome-ignore lint/suspicious/noArrayIndexKey: the engine knows a plan by its number.
                  key={i}
                  checked={chosen.includes(i)}
                  onCheckedChange={(v) =>
                    change({ plans: v === true ? [...chosen, i] : chosen.filter((k) => k !== i) })
                  }
                >
                  {plan.title || t("Plan {n}", { n: i + 1 })}
                </Checkbox>
              );
            })}
          </Section>
        ) : null}
        {state.status === "loading" ? (
          <p role="status" className="text-text-dim">
            {t("Looking at the plan…")}
          </p>
        ) : null}
        {state.status === "error" ? (
          <p role="alert" className="text-danger">
            {state.message}
          </p>
        ) : null}
        {preview !== null && walls === 0 ? (
          <p role="status" className="text-warn">
            {t(
              "No walls were found. Show the layers of the floor plan, or select it and use only the selection.",
            )}
          </p>
        ) : null}
        {preview === null ? null : <Found preview={preview} />}
      </div>
    </Panel3d>
  );
}
