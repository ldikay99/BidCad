import { activeDocument, useEngineState, useRecentEntries } from "../../engine/index.ts";
import { buildMenus, type MenuModel } from "./model.ts";

/**
 * The 11 menus as models, generated from the engine's registry and the curated layout. The menu bar
 * (large viewports) and the menu drawer (small ones) render the same model, so they never differ.
 */
export function useMenus(): readonly MenuModel[] {
  const commands = useEngineState((s) => s.commands);
  const ready = useEngineState((s) => s.status === "ready");
  const docs = useEngineState((s) => s.docs);
  const activeDoc = useEngineState((s) => s.activeDoc);
  const hasDoc = useEngineState((s) => activeDocument(s) !== null);
  const recent = useRecentEntries();
  return buildMenus(commands, {
    ready,
    hasDoc,
    docs,
    activeDoc,
    ...(recent === null ? {} : { recent }),
  });
}
