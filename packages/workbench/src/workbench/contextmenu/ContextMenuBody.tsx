import { ContextMenuItem, ContextMenuSeparator, ContextMenuSub, Icon } from "@bidcad/ui-kit";
import { useEngineState } from "../../engine/index.ts";
import { buildContextMenu, type ContextEntry, type ContextTarget, type MenuSnapshot } from "./model.ts";
import { useContextActions } from "./useContextActions.ts";
import { useContextLabels } from "./useContextLabels.ts";

function useSnapshot(): MenuSnapshot {
  return {
    ready: useEngineState((s) => s.status === "ready"),
    hasDoc: useEngineState((s) => s.activeDoc !== null),
    commands: useEngineState((s) => s.commands),
    selection: useEngineState((s) => s.selection.length),
    running: useEngineState((s) => s.running),
    prompt: useEngineState((s) => s.prompt),
    recall: useEngineState((s) => s.recall),
    docs: useEngineState((s) => s.docs),
    activeDoc: useEngineState((s) => s.activeDoc),
    layouts: useEngineState((s) => s.layouts),
    layers: useEngineState((s) => s.layers),
    currentLayer: useEngineState((s) => s.currentLayer),
  };
}

/** The items of the menu for `target`: rebuilt from the engine's mirror each time the menu is open. */
export function MenuBody({
  target,
  onRenameLayout,
  onFocusProperties,
}: {
  target: ContextTarget;
  onRenameLayout: (name: string) => void;
  onFocusProperties: () => void;
}) {
  const snapshot = useSnapshot();
  const run = useContextActions({ renameLayout: onRenameLayout, focusProperties: onFocusProperties });
  const label = useContextLabels();
  const entries = buildContextMenu(target, snapshot);
  const render = (list: readonly ContextEntry[]) =>
    list.map((entry) => {
      if (entry.kind === "separator") return <ContextMenuSeparator key={entry.key} />;
      if (entry.kind === "submenu") {
        return (
          <ContextMenuSub key={entry.key} label={label(entry.label)} icon={null}>
            {entry.entries.length === 0 ? (
              <ContextMenuItem disabled>{label({ id: "none" })}</ContextMenuItem>
            ) : (
              render(entry.entries)
            )}
          </ContextMenuSub>
        );
      }
      return (
        <ContextMenuItem
          key={entry.key}
          icon={entry.icon === undefined ? null : <Icon name={entry.icon} size={16} />}
          shortcut={entry.shortcut}
          disabled={!entry.enabled}
          data-command={entry.action.type === "command" ? entry.action.id : undefined}
          onSelect={() => run(entry.action)}
        >
          {label(entry.label)}
        </ContextMenuItem>
      );
    });
  return render(entries);
}
