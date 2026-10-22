import { EngineCrashed, type EntitiesSummary, type JsonValue } from "@bidcad/engine-client";
import { useEffect, useState } from "react";
import { activeDocument, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { type PropObject, parseObjects } from "./model.ts";

/** How many selected objects are described in detail (the rest only count towards "varies"). */
export const DETAIL_LIMIT = 500;

export interface SelectionData {
  /** `query.entities` for the selection: the count, the kinds and the properties they share. */
  summary: EntitiesSummary;
  /** The first objects in detail (`properties`): transparency and the per-kind fields. */
  objects: readonly PropObject[];
}

/**
 * The selection's properties, fetched from the engine whenever the selection or the drawing changes
 * (the active document's revision is the key). The previous answer stays on screen while the next one
 * is on its way, so editing never flickers. `null`: nothing selected.
 */
export function useSelectionProperties(): SelectionData | null {
  const session = useEngineSession();
  const ready = useEngineState((s) => s.status === "ready");
  const selection = useEngineState((s) => s.selection);
  const revision = useEngineState((s) => activeDocument(s)?.revision ?? -1);
  const docUid = useEngineState((s) => activeDocument(s)?.uid ?? null);
  const [data, setData] = useState<SelectionData | null>(null);
  const wanted = ready && docUid !== null && selection.length > 0;

  // Syncs with the engine (an external system): one request pair per selection and drawing revision.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `revision` and `selection` are the triggers.
  useEffect(() => {
    if (!wanted) {
      setData(null);
      return;
    }
    let current = true;
    (async () => {
      try {
        const summary = (await session.call("query.entities", { limit: DETAIL_LIMIT })).value;
        const handles = summary.entities.map((e) => e.handle);
        const described = (await session.call("cmd.execute", { id: "properties", params: { handles } }))
          .value;
        if (current) setData({ summary, objects: parseObjects(described as JsonValue) });
      } catch (e) {
        if (current && !(e instanceof EngineCrashed)) setData(null);
      }
    })();
    return () => {
      current = false;
    };
  }, [session, wanted, revision, selection, docUid]);

  return wanted ? data : null;
}

/** What the engine says about the drawing itself when nothing is selected. */
export interface DrawingInfo {
  layer: string;
  color: string;
  linetype: string;
  lineweight: string;
  linetypeScale: number | undefined;
  textStyle: string;
  dimStyle: string;
  /** `INSUNITS` (the drawing's insertion units code), when the engine answered. */
  insunits: number | undefined;
}

function str(value: JsonValue | undefined): string {
  return typeof value === "string" ? value : "";
}

/** The current layer, colour, linetype and units of the active drawing (refetched when its tables change). */
export function useDrawingInfo(): DrawingInfo | null {
  const session = useEngineSession();
  const ready = useEngineState((s) => s.status === "ready");
  const docUid = useEngineState((s) => activeDocument(s)?.uid ?? null);
  const tablesEpoch = useEngineState((s) => s.tablesEpoch);
  const selected = useEngineState((s) => s.selection.length > 0);
  const [info, setInfo] = useState<DrawingInfo | null>(null);
  const wanted = ready && docUid !== null && !selected;

  // biome-ignore lint/correctness/useExhaustiveDependencies: `tablesEpoch` is the trigger (the current layer moved).
  useEffect(() => {
    if (!wanted) return;
    let current = true;
    (async () => {
      try {
        const general = (await session.call("cmd.execute", { id: "properties", params: {} })).value;
        const units = (await session.call("cmd.execute", { id: "getvar", params: { name: "INSUNITS" } }))
          .value;
        const g = typeof general === "object" && general !== null && !Array.isArray(general) ? general : {};
        const u = typeof units === "object" && units !== null && !Array.isArray(units) ? units : {};
        if (!current) return;
        const scale = g.linetypeScale;
        setInfo({
          layer: str(g.layer),
          color: str(g.color),
          linetype: str(g.linetype),
          lineweight: str(g.lineweight),
          linetypeScale: typeof scale === "number" ? scale : undefined,
          textStyle: str(g.textStyle),
          dimStyle: str(g.dimStyle),
          insunits: typeof u.value === "number" ? u.value : undefined,
        });
      } catch (e) {
        if (current && !(e instanceof EngineCrashed)) setInfo(null);
      }
    })();
    return () => {
      current = false;
    };
  }, [session, wanted, docUid, tablesEpoch]);

  return wanted ? info : null;
}
