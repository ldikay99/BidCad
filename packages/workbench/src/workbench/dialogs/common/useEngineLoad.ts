import { useEffect, useState } from "react";
import { type EngineSession, useEngineSession } from "../../../engine/index.ts";
import { errorText } from "./errors.ts";

export type LoadState<T> =
  | { readonly status: "loading" }
  | { readonly status: "ready"; readonly data: T }
  | { readonly status: "error"; readonly message: string };

/**
 * Reads what a dialog shows from the engine when it opens (and again after `reload()`): the answer of
 * `load`, which must be a stable function (declared at module level) and may take one primitive
 * argument. Nothing is cached between openings, so a dialog always shows what the drawing holds now.
 */
export function useEngineLoad<T, A = undefined>(
  load: (session: EngineSession, arg: A) => Promise<T>,
  arg?: A,
): {
  state: LoadState<T>;
  reload: () => void;
} {
  const session = useEngineSession();
  const [state, setState] = useState<LoadState<T>>({ status: "loading" });
  const [epoch, setEpoch] = useState(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `epoch` is the trigger of a reload.
  useEffect(() => {
    let cancelled = false;
    load(session, arg as A).then(
      (data) => {
        if (!cancelled) setState({ status: "ready", data });
      },
      (e: unknown) => {
        if (!cancelled) setState({ status: "error", message: errorText(e) });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [session, load, arg, epoch]);
  return { state, reload: () => setEpoch((n) => n + 1) };
}
