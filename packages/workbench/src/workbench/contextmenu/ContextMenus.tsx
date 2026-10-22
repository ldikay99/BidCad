import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuSub,
  ContextMenuTrigger,
  Icon,
} from "@bidcad/ui-kit";
import { type MouseEvent, type PointerEvent, type ReactElement, useEffect, useRef, useState } from "react";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useUiStore } from "../../state/ui.ts";
import { classifyTarget, isEditable } from "./classify.ts";
import { buildContextMenu, type ContextEntry, type ContextTarget, type MenuSnapshot } from "./model.ts";
import { RenameLayoutDialog } from "./RenameLayoutDialog.tsx";
import { RightClickTracker } from "./rightClick.ts";
import { useContextActions } from "./useContextActions.ts";
import { useContextLabels } from "./useContextLabels.ts";

/**
 * The shortcut menus of the workbench. It wraps the workbench's root element: a secondary click anywhere
 * inside is classified (canvas, command line, file tab, layout tab, Layers palette, Properties palette)
 * and the menu for that place opens. Over the canvas, while a command runs, the secondary button is
 * Enter or the menu as the user's right-click setting says (see `RightClickTracker`); text fields keep
 * the browser's own menu.
 */
export function ContextMenus({ children }: { children: ReactElement }) {
  const session = useEngineSession();
  const uiStore = useUiStore();
  const [target, setTarget] = useState<ContextTarget>({ kind: "canvas" });
  const [renaming, setRenaming] = useState<string | null>(null);
  const rootRef = useRef<HTMLElement | null>(null);
  /** The `contextmenu` event this component sends itself is being handled (see `showMenuAt`). */
  const resending = useRef(false);

  /**
   * Opens the menu at a point of the screen. The canvas cancels the system's `contextmenu` event (it has
   * no menu of its own, and the engine takes the secondary button), and the menu primitive ignores a
   * cancelled event; so the menu is opened with a new event sent to the workbench's root element.
   */
  const showMenuAt = (x: number, y: number) => {
    resending.current = true;
    try {
      rootRef.current?.dispatchEvent(
        new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 2 }),
      );
    } finally {
      resending.current = false;
    }
  };

  const [tracker] = useState(
    () =>
      new RightClickTracker({
        settings: () => {
          const { rightClick, rightClickDelay } = uiStore.getState();
          return { mode: rightClick, delay: rightClickDelay };
        },
        running: () => session.store.getState().running !== null,
        enter: () => void session.submit(""),
        // The menu opens where the button went down, as if the system had sent the event now.
        openMenu: ({ x, y }) => showMenuAt(x, y),
      }),
  );
  useEffect(() => () => tracker.dispose(), [tracker]);

  const handlePointerDown = (event: PointerEvent<HTMLElement>) => {
    if (event.button !== 2 || !(event.target instanceof Element)) return;
    if (!event.target.closest('[data-testid="canvas-host"]')) return;
    rootRef.current = event.currentTarget;
    if (tracker.press(event) === "swallow") event.stopPropagation();
  };

  const handleContextMenu = (event: MouseEvent<HTMLElement>) => {
    rootRef.current = event.currentTarget;
    if (resending.current) {
      // The event sent by `showMenuAt`: it is for the canvas, and the menu primitive may take it.
      setTarget({ kind: "canvas" });
      return;
    }
    const element = event.target;
    const place = element instanceof Element ? classifyTarget(element) : null;
    // Text fields keep the browser's own menu (cut, copy, paste, spelling); the command line has its own.
    if (element instanceof Element && isEditable(element) && place?.kind !== "commandLine") {
      event.stopPropagation();
      return;
    }
    if (place === null || place.kind === "canvas") {
      event.preventDefault();
      event.stopPropagation();
      if (place !== null && tracker.menu() === "open") showMenuAt(event.clientX, event.clientY);
      return;
    }
    setTarget(place);
  };

  const focusProperties = () => {
    const region = rootRef.current?.querySelector('[data-bc-context="properties"]');
    region?.querySelector<HTMLElement>("input, button, [tabindex]")?.focus();
  };

  return (
    <ContextMenu>
      <ContextMenuTrigger
        asChild
        onPointerDownCapture={handlePointerDown}
        onContextMenuCapture={handleContextMenu}
      >
        {children}
      </ContextMenuTrigger>
      <ContextMenuContent>
        <MenuBody target={target} onRenameLayout={setRenaming} onFocusProperties={focusProperties} />
      </ContextMenuContent>
      {renaming === null ? null : <RenameLayoutDialog name={renaming} onClose={() => setRenaming(null)} />}
    </ContextMenu>
  );
}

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
function MenuBody({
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
