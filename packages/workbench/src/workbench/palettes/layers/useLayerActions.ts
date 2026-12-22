import { EngineCrashed, type JsonValue } from "@bidcad/engine-client";
import { useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import type { JsonObject } from "../../dialogs/common/json.ts";
import { parseApplyRefusal } from "../../dialogs/layers/model.ts";
import type { SetPlan } from "./switches.ts";

/** What the list says about the last action: a refusal of the engine, or something worth knowing. */
export interface Notice {
  kind: "error" | "note";
  text: string;
}

/** Every change the palette makes is an engine command; this runs them and keeps what the engine said. */
export function useLayerActions() {
  const { t } = useI18n();
  const session = useEngineSession();
  const [notice, setNotice] = useState<Notice | null>(null);

  const run = async (id: string, params: JsonValue): Promise<boolean> => {
    try {
      await session.runCommand(id, params);
      setNotice(null);
      return true;
    } catch (e) {
      if (!(e instanceof EngineCrashed)) {
        setNotice({ kind: "error", text: describe(e, params) });
      }
      return false;
    }
  };

  /** One `layer.apply` call: one undo step. Nothing is sent when nothing would change. */
  const apply = async (params: JsonObject): Promise<boolean> =>
    Object.keys(params).length === 0 ? true : run("layer.apply", params);

  /** `set` entries, with a note when the current layer had to stay thawed. */
  const applySet = async ({ set, keptCurrent }: SetPlan, current: string): Promise<boolean> => {
    const done = await apply(set.length === 0 ? {} : { set });
    if (done && keptCurrent) {
      setNotice({ kind: "note", text: t("The current layer stays thawed: {name}.", { name: current }) });
    }
    return done;
  };

  return { run, apply, applySet, notice, clear: () => setNotice(null) };
}

/** The engine names a refused entry (`set[2]: …`): the layer it was about is said instead. */
function describe(error: unknown, params: JsonValue): string {
  const message = error instanceof Error ? error.message : String(error);
  const refusal = parseApplyRefusal(message);
  if (refusal === null || refusal.list !== "set") return message;
  const entry = (params as { set?: { name?: string }[] } | null)?.set?.[refusal.index];
  return entry?.name === undefined ? message : `${entry.name}: ${refusal.message}`;
}
