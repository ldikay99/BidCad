import type { JsonValue } from "@bidcad/engine-client";
import { useEffect, useState } from "react";
import { type EngineState, useEngineSession, useEngineState } from "../../engine/index.ts";
import { asObject, num, str } from "../dialogs/common/json.ts";

/* Whether the 3D model made from the plan is as the plan is now (`model3d.status`). */

export interface PlanStatus {
  /** There is a model made from the plan. */
  model: boolean;
  /** The drawing keeps what the model comes from; an old one does so once it was updated. */
  known: boolean;
  /** The model follows the plan by itself. */
  follow: boolean;
  behind: boolean;
  /** Objects an update changes, by what happens to them. */
  count: number;
  changed: number;
  added: number;
  removed: number;
  restored: number;
  /** Why it cannot be updated, as the engine says it. */
  problem: string;
}

export function planStatus(value: JsonValue | undefined): PlanStatus {
  const o = asObject(value);
  return {
    model: o.model === true,
    known: o.known === true,
    follow: o.follow === true,
    behind: o.behind === true,
    count: num(o.count, 0),
    changed: num(o.changed, 0),
    added: num(o.added, 0),
    removed: num(o.removed, 0),
    restored: num(o.restored, 0),
    problem: str(o.problem),
  };
}

/** The question waits until the person pauses: after a change of the plan it is read again. */
const PAUSE = 700;

/** The drawing may have a model of its plan: those are on layers of their own. */
const mayHaveModel = (s: EngineState) => s.layers.some((l) => l.name.toUpperCase().startsWith("3D-"));

/**
 * The state of the model, asked again after every change of the drawing once no command is running.
 * `null` until it is known. `always` asks at once, and also for a drawing without the model's layers.
 * `refresh` asks without waiting, for what the caller changed itself.
 */
export function usePlanStatus(always = false): {
  status: PlanStatus | null;
  refresh: () => Promise<void>;
} {
  const session = useEngineSession();
  const doc = useEngineState((s) => s.activeDoc);
  const revision = useEngineState((s) => s.revision);
  const ask = useEngineState(
    (s) => s.running === null && s.activeDoc !== null && (always || mayHaveModel(s)),
  );
  const [known, setKnown] = useState<{ doc: number | null; status: PlanStatus } | null>(null);
  const mine = known !== null && known.doc === doc;
  const wait = always && !mine ? 0 : PAUSE;
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new revision is what makes it ask again.
  useEffect(() => {
    if (!ask) return;
    let cancelled = false;
    const timer = setTimeout(() => {
      session.runCommand("model3d.status", {}).then(
        (value) => {
          if (!cancelled) setKnown({ doc, status: planStatus(value) });
        },
        () => undefined,
      );
    }, wait);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [session, doc, revision, ask]);
  const refresh = () =>
    session.runCommand("model3d.status", {}).then(
      (value) => setKnown({ doc, status: planStatus(value) }),
      () => undefined,
    );
  return { status: mine ? known.status : null, refresh };
}
