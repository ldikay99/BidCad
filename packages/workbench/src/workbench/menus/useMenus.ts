import { activeDocument, useEngineState, useRecentEntries } from "../../engine/index.ts";
import { useUi } from "../../state/ui.ts";
import { ONLY_DRAWING_ACTION } from "../shell/onlyDrawing.ts";
import { useShellLayout } from "../shell/useShellLayout.ts";
import { useShortcutChord } from "../shortcuts/useShortcutChord.ts";
import { buildMenus, type MenuModel, type PanelsContext } from "./model.ts";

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
  const panels = usePanelsContext();
  return buildMenus(commands, {
    ready,
    hasDoc,
    docs,
    activeDoc,
    panels,
    ...(recent === null ? {} : { recent }),
  });
}

function usePanelsContext(): PanelsContext {
  const regions = useUi((state) => state.regions);
  const toolsNarrow = useUi((state) => state.toolsNarrow);
  const onlyDrawing = useUi((state) => state.onlyDrawing);
  const chord = useShortcutChord(ONLY_DRAWING_ACTION);
  const { layout } = useShellLayout();
  return {
    regions,
    toolsNarrow,
    onlyDrawing,
    chord,
    tools: layout.tools === "dock" ? "full" : layout.tools === "rail" ? "rail" : null,
    dock: layout.palettes === "dock",
    history: layout.commandLine !== "docked-row",
  };
}
