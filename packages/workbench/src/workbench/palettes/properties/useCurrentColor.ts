import { type ColorInfo, EngineCrashed } from "@bidcad/engine-client";
import { useEffect, useState } from "react";
import { activeDocument, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { readCurrentColor } from "../../dialogs/pickers/currentColor.ts";

/**
 * The colour new objects get, exactly as the engine holds it (`readCurrentColor`), refetched when the
 * drawing changes. `null` until the engine has answered. The previous answer stays while the next is on its
 * way, so the swatch never flickers.
 */
export function useCurrentColor(): ColorInfo | null {
  const session = useEngineSession();
  const docUid = useEngineState((s) => activeDocument(s)?.uid ?? null);
  const revision = useEngineState((s) => activeDocument(s)?.revision ?? -1);
  const tablesEpoch = useEngineState((s) => s.tablesEpoch);
  const [color, setColor] = useState<ColorInfo | null>(null);

  // Syncs with the engine (an external system): one read pair per drawing revision.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `revision` and `tablesEpoch` are the triggers.
  useEffect(() => {
    if (docUid === null) return;
    let current = true;
    (async () => {
      try {
        const read = await readCurrentColor(session);
        if (current) setColor(read);
      } catch (e) {
        if (current && !(e instanceof EngineCrashed)) setColor(null);
      }
    })();
    return () => {
      current = false;
    };
  }, [session, docUid, revision, tablesEpoch]);

  return docUid === null ? null : color;
}
