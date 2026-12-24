import type { JsonValue } from "@bidcad/engine-client";
import { Button, Tabs, TabsContent, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { errorText } from "../../dialogs/common/errors.ts";
import { asObject } from "../../dialogs/common/json.ts";
import { type PickedPoint, usePick } from "../../dialogs/common/pick.tsx";
import { is3d, show3d } from "../actions.ts";
import { conflictsOf, type PlanConflict } from "../fromPlanData.ts";
import { Panel3d } from "../PanelFrame3d.tsx";
import { usePlanStatus } from "../planStatus.ts";
import { shownSplit } from "../split.ts";
import { AddStorey, type Where } from "./AddStorey.tsx";
import { showArea, showFinding } from "./actions.ts";
import {
  askCheck,
  buildingOf,
  changeCheck,
  type StoreysTab,
  takeCheck,
  useBuildingCheck,
} from "./building.ts";
import { type Area, checkOf, type Finding, fromTop, hasFindings, type Storey } from "./data.ts";
import { type FindingDoes, Findings } from "./Findings.tsx";
import { useLengths } from "./lengths.ts";
import { Questions } from "./Questions.tsx";
import { Said } from "./Said.tsx";
import { reordered, StoreyCut } from "./StoreyCut.tsx";
import { StoreyEditor } from "./StoreyEditor.tsx";
import { useStoreys } from "./useStoreys.ts";
import { wordsFor } from "./words.ts";

/**
 * The storeys of the building: what is proposed from the plan and what is decided, the questions that are
 * still open, and what is wrong with the building. Everything is done with commands of the engine.
 */
export default function StoreysPanel() {
  const { t, tp } = useI18n();
  const session = useEngineSession();
  const store = buildingOf(session);
  const tab = useStore(store, (s) => s.tab);
  const len = useLengths();
  const words = wordsFor({ t, tp }, len);
  const { storeys, notes, busy, error, run } = useStoreys();
  const { check, asking, error: checkError } = useBuildingCheck(true);
  const { status, refresh } = usePlanStatus(true);
  const metresPerUnit = useEngineState((s) => s.view3d?.metresPerUnit) ?? 0.001;
  const pick = usePick();
  const [open, setOpen] = useState<number | null>(null);
  const [working, setWorking] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  const [conflicts, setConflicts] = useState<readonly PlanConflict[]>([]);
  const locked = busy || working;
  // The frame in the plan goes with the palette.
  useEffect(() => () => store.setState({ hover: null }), [store]);

  const all = storeys?.storeys ?? [];
  const cut = fromTop(all);
  const unused = all.filter((s) => !s.used);
  const questions = storeys?.questions ?? [];
  const hover = (area: Area | null) => store.setState({ hover: area });

  /** Runs one thing that takes several requests, saying why when the engine refuses. */
  const attempt = async (what: () => Promise<void>) => {
    setWorking(true);
    setRefused(null);
    try {
      await what();
    } catch (e) {
      setRefused(errorText(e));
    } finally {
      setWorking(false);
    }
  };

  /** Points are picked in the plan: a 3D view alone gives way to it meanwhile. */
  const pickPoints = async (messages: readonly string[]): Promise<readonly PickedPoint[] | null> => {
    const state = session.store.getState();
    const solid = is3d(state) && shownSplit(state) === null;
    if (solid) await show3d(session, false);
    const points: PickedPoint[] = [];
    for (const message of messages) {
      const [point] = (await pick.start({ mode: "point", message }))?.points ?? [];
      if (point === undefined) break;
      points.push(point);
    }
    if (solid) await show3d(session, true);
    return points.length === messages.length ? points : null;
  };

  const pickArea = async (): Promise<JsonValue | null> => {
    const points = await pickPoints([t("Click one corner around the plan"), t("Click the opposite corner")]);
    return points === null ? null : points.map((p) => [...p]);
  };

  const does = {
    run,
    pickArea: (s: Storey) =>
      void attempt(async () => {
        const area = await pickArea();
        if (area !== null) await run("model3d.storeys.set", { storey: s.id, area });
      }),
    alignByPoints: (s: Storey) =>
      void attempt(async () => {
        const below = cut[cut.findIndex((x) => x.id === s.id) + 1];
        const points = await pickPoints([
          t("Click a point of the plan of “{name}”", { name: s.name }),
          t("Click the same point on the plan of “{name}”", { name: below?.name ?? "" }),
        ]);
        const [here, there] = points ?? [];
        if (here === undefined || there === undefined) return;
        await run("model3d.storeys.align", { storey: s.id, here: [...here], there: [...there] });
      }),
  };

  const add = (storey: { name: string; where: Where; choosePlan: boolean }) =>
    void attempt(async () => {
      const next = storey.where === "above" ? cut[0] : cut.at(-1);
      const params: Record<string, JsonValue> = {};
      if (storey.name !== "") params.name = storey.name;
      if (next !== undefined) params[storey.where] = next.id;
      if (storey.choosePlan) {
        const area = await pickArea();
        if (area === null) return;
        params.area = area;
      }
      await run("model3d.storeys.add", params);
    });

  const reorder = (ids: readonly number[]) => void run("model3d.storeys.reorder", { storeys: [...ids] });
  const stepOf = (id: number, by: -1 | 1) => {
    const ids = reordered(cut, id, cut.findIndex((s) => s.id === id) + by);
    return ids === null ? null : () => reorder(ids);
  };

  const update = () =>
    attempt(async () => {
      const answer = await session.runCommand("model3d.update", {});
      setConflicts(conflictsOf(answer));
      if (hasFindings(answer)) takeCheck(session, checkOf(answer));
      await refresh();
    });

  const correct = (command: Finding["command"]) => {
    if (command === null) return;
    // A change of the storeys reaches a model that does not follow by itself with an update; both are
    // one step to undo.
    const ofPlan = command.id.startsWith("model3d.storeys.") || command.id === "model3d.plan.say";
    const both = ofPlan && status?.model && !status.follow && status.problem === "";
    void attempt(async () => {
      if (both) await session.runCommand("undo", { mode: "begin" });
      try {
        await session.runCommand(command.id, command.params);
        if (both) setConflicts(conflictsOf(await session.runCommand("model3d.update", {})));
      } finally {
        if (both) await session.runCommand("undo", { mode: "end" });
      }
      await askCheck(session);
      await refresh();
    });
  };

  const findingDoes: FindingDoes = {
    show: (f) =>
      void attempt(() =>
        showFinding(
          session,
          f,
          all.find((s) => s.id === f.storey),
          metresPerUnit,
        ),
      ),
    correct: (f) => correct(f.command),
    answer: ({ answers }, is) =>
      correct(answers === null ? null : { id: answers.id, params: { ...asObject(answers.params), is } }),
    dismiss: async (f, reason) => {
      let done = false;
      await attempt(async () => {
        await changeCheck(session, "model3d.check.dismiss", { finding: f.id, reason });
        done = true;
      });
      return done;
    },
    restore: (finding) => void attempt(() => changeCheck(session, "model3d.check.restore", { finding })),
  };

  const count = check === null ? null : check.findings.length + check.more;
  const behind = status?.model === true && status.behind;
  const failure = refused ?? error ?? checkError;

  return (
    <>
      {pick.bar}
      <Panel3d
        title={t("Storeys")}
        wide
        tall
        hidden={pick.picking}
        footer={
          <div className="flex flex-col gap-1">
            {failure === null ? null : (
              <p role="alert" className="text-xs break-words text-danger">
                {failure}
              </p>
            )}
            {behind ? (
              <p className="text-xs text-warn">{t("The 3D model is not as the storeys are now.")}</p>
            ) : null}
            <div className="flex flex-wrap justify-end gap-1">
              {status?.model === true ? (
                <Button
                  variant="primary"
                  disabled={locked || status.problem !== "" || (status.known && !status.behind)}
                  onClick={() => void update()}
                >
                  {t("Update 3D model")}
                </Button>
              ) : (
                <Button variant="primary" onClick={() => session.three.setState({ panel: "fromPlan" })}>
                  {t("Make the 3D model…")}
                </Button>
              )}
            </div>
          </div>
        }
      >
        <Tabs
          value={tab}
          onValueChange={(v) => store.setState({ tab: v as StoreysTab })}
          className="flex min-h-0 flex-col"
        >
          <TabsList aria-label={t("Storeys")} className="shrink-0 border-b border-panel-border px-1">
            <TabsTrigger value="storeys">{t("Storeys")}</TabsTrigger>
            <TabsTrigger value="checks">
              {count === null || count === 0 ? t("Checks") : t("Checks ({count})", { count })}
            </TabsTrigger>
          </TabsList>
          <TabsContent value="storeys" className="flex flex-col gap-3 p-2">
            {storeys === null ? (
              <p role="status" className="text-text-dim">
                {t("Reading the storeys…")}
              </p>
            ) : (
              <>
                <Questions
                  questions={questions}
                  words={words}
                  len={len}
                  busy={locked}
                  onAnswer={(id, value) =>
                    void run("model3d.storeys.accept", { answers: { [id]: value }, questions: [] })
                  }
                  onAcceptAll={() => void run("model3d.storeys.accept", {})}
                  onShow={(q) => void attempt(async () => void (q.area && (await showArea(session, q.area))))}
                />
                {cut.length === 0 ? (
                  <p className="text-text-dim">{t("There are no storeys yet: no floor plan was found.")}</p>
                ) : (
                  <StoreyCut
                    storeys={cut}
                    len={len}
                    open={open}
                    busy={locked}
                    onOpen={setOpen}
                    onReorder={reorder}
                    onHover={hover}
                    editor={(s) => (
                      <StoreyEditor
                        storey={s}
                        below={cut[cut.findIndex((x) => x.id === s.id) + 1]}
                        words={words}
                        len={len}
                        busy={locked}
                        does={does}
                        move={{ up: stepOf(s.id, -1), down: stepOf(s.id, 1) }}
                      />
                    )}
                  />
                )}
                <AddStorey busy={locked} onAdd={add} />
                {unused.length === 0 ? null : (
                  <section aria-label={t("Not in the model")} className="flex flex-col gap-1">
                    <h3 className="text-xs font-semibold text-text-dim">{t("Not in the model")}</h3>
                    <ul className="flex flex-col gap-1">
                      {unused.map((s) => (
                        <li
                          key={s.id}
                          data-storey={s.id}
                          className="flex items-start justify-between gap-2 rounded-bc border border-dashed border-panel-border p-2"
                          onPointerEnter={() => hover(s.area)}
                          onPointerLeave={() => hover(null)}
                        >
                          <div className="min-w-0">
                            <p className="break-words">{s.name}</p>
                            <Said stated={s.stated.used} words={words} busy={locked} />
                          </div>
                          <Button
                            disabled={locked}
                            onClick={() => void run("model3d.storeys.set", { storey: s.id, used: true })}
                          >
                            {t("Use it")}
                          </Button>
                        </li>
                      ))}
                    </ul>
                  </section>
                )}
                {notes.length === 0 ? null : (
                  <ul role="status" className="text-xs text-text-dim">
                    {notes
                      // The footer says that the model is behind.
                      .filter((n) => !behind || !n.includes("model3d.update"))
                      .map((n) => (
                        <li key={n}>{n}</li>
                      ))}
                  </ul>
                )}
              </>
            )}
          </TabsContent>
          <TabsContent value="checks" className="flex flex-col gap-2 p-2">
            <div className="flex items-center justify-between gap-2">
              <span role="status" className="text-xs text-text-dim">
                {asking ? t("Checking…") : ""}
              </span>
              <Button disabled={asking || locked} onClick={() => void askCheck(session)}>
                {t("Check again")}
              </Button>
            </div>
            {conflicts.length === 0 ? null : (
              <section aria-label={t("Left to look at")} className="flex flex-col gap-1">
                <h3 className="text-xs font-semibold text-warn">{t("Left to look at")}</h3>
                <ul className="list-disc ps-4 text-xs">
                  {conflicts.map((c) => (
                    <li key={`${c.handle} ${c.message}`}>{words.conflict(c).message}</li>
                  ))}
                </ul>
              </section>
            )}
            {check === null ? null : (
              <Findings check={check} words={words} busy={locked || asking} does={findingDoes} />
            )}
          </TabsContent>
        </Tabs>
      </Panel3d>
    </>
  );
}
