import { useEffect, useState } from "react";
import { activeDocument, useEngineSession, useEngineState } from "../../engine/index.ts";
import { OSNAP_OFF } from "../statusbar/modes.ts";
import { changesColour, isTypedPoint, isUndo, type Progress } from "./steps.ts";

/**
 * What the tour watches: the engine's mirror (the drawing's entity count, the running command, the layer
 * table, the drafting toggles, the typed inputs, the Save As dialog and the saved notice) plus two counters
 * of committed commands (a colour change, an undo) that no mirrored field shows. Each field is selected on
 * its own, so the tour re-renders only when one of them changes. Mount it only while the tour runs.
 */
export function useProgress(): Progress {
  const session = useEngineSession();
  const status = useEngineState((s) => s.status);
  const docUid = useEngineState((s) => activeDocument(s)?.uid ?? null);
  const entities = useEngineState((s) => activeDocument(s)?.entities ?? 0);
  const running = useEngineState((s) => s.running);
  const layers = useEngineState((s) => s.layers.length);
  const osnapOn = useEngineState((s) => s.drafting !== null && (s.drafting.osmode & OSNAP_OFF) === 0);
  const typedPoints = useEngineState((s) => s.recall.filter(isTypedPoint).length);
  const saveAsOpen = useEngineState((s) => s.dialog?.kind === "saveAs");
  const savedNotice = useEngineState((s) =>
    s.notices.reduce((id, n) => (n.code === "saved" ? Math.max(id, n.id) : id), 0),
  );
  const [counts, setCounts] = useState({ colour: 0, undo: 0 });

  // The deltas carry the committed commands; the mirror does not keep them.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `status` re-subscribes after the engine restarted.
  useEffect(() => {
    const engine = session.engine;
    if (engine === null) return undefined;
    return engine.onDelta((delta) => {
      let colour = 0;
      let undo = 0;
      for (const c of delta.committed) {
        const id = c.kind === "execute" ? c.id : c.name;
        if (changesColour(id)) colour += 1;
        if (isUndo(id)) undo += 1;
      }
      if (colour > 0 || undo > 0) setCounts((n) => ({ colour: n.colour + colour, undo: n.undo + undo }));
    });
  }, [session, status]);

  return {
    docUid,
    entities,
    running,
    layers,
    osnapOn,
    typedPoints,
    colourChanges: counts.colour,
    undos: counts.undo,
    saveAsOpen,
    savedNotice,
  };
}
