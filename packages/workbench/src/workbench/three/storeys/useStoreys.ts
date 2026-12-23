import type { JsonValue } from "@bidcad/engine-client";
import { useEffect, useState } from "react";
import { pushHistory, useEngineSession } from "../../../engine/index.ts";
import { errorText } from "../../dialogs/common/errors.ts";
import { asObject, str } from "../../dialogs/common/json.ts";
import { changes } from "./building.ts";
import { type Storeys, storeysOf } from "./data.ts";

export interface StoreysState {
  /** `null` while they are read for the first time. */
  storeys: Storeys | null;
  /** What the last command said about what else changed. */
  notes: readonly string[];
  busy: boolean;
  error: string | null;
  /** Runs a storey command; what it answers is shown. `false` when it was refused. */
  run: (id: string, params: JsonValue) => Promise<boolean>;
}

/** The storeys of the active drawing, read again after every change of it. */
export function useStoreys(): StoreysState {
  const session = useEngineSession();
  const [storeys, setStoreys] = useState<Storeys | null>(null);
  const [notes, setNotes] = useState<readonly string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    let asked = 0;
    const read = () => {
      const mine = ++asked;
      session.runCommand("model3d.storeys", {}).then(
        (v) => {
          if (live && mine === asked) setStoreys(storeysOf(v));
        },
        (e: unknown) => {
          if (live && mine === asked) setError(errorText(e));
        },
      );
    };
    read();
    const off = session.engine?.onDelta((d) => {
      if (changes(d)) read();
    });
    return () => {
      live = false;
      off?.();
    };
  }, [session]);
  const run = async (id: string, params: JsonValue) => {
    setBusy(true);
    setError(null);
    try {
      const answer = await session.runCommand(id, params);
      const next = storeysOf(answer);
      setStoreys(next);
      setNotes(next.notes);
      pushHistory(session.store, [{ text: str(asObject(answer).message), kind: "engine" }]);
      return true;
    } catch (e) {
      setError(errorText(e));
      return false;
    } finally {
      setBusy(false);
    }
  };
  return { storeys, notes, busy, error, run };
}
