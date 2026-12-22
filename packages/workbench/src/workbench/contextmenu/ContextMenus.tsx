import { ContextMenu, ContextMenuContent, ContextMenuTrigger } from "@bidcad/ui-kit";
import {
  type MouseEvent,
  type PointerEvent,
  type ReactElement,
  Suspense,
  useEffect,
  useRef,
  useState,
} from "react";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useUiStore } from "../../state/ui.ts";
import { preloadAllowed, preloadable, preloadWhenIdle } from "../dialogs/preload.ts";
import { is3d } from "../three/actions.ts";
import { classifyTarget, isEditable } from "./classify.ts";
import type { ContextTarget } from "./model.ts";
import { RenameLayoutDialog } from "./RenameLayoutDialog.tsx";
import { RightClickTracker } from "./rightClick.ts";

/*
 * What the menus list (the entries of every place, their labels and the actions behind them) is loaded
 * apart from the workbench: a production build fetches it in idle time once the engine is up, and a
 * secondary click starts loading it at once, so the first menu opens as quickly as the later ones.
 */
const MenuBody = preloadable(() => import("./ContextMenuBody.tsx").then((m) => ({ default: m.MenuBody })));

/**
 * The shortcut menus of the workbench. It wraps the workbench's root element: a secondary click anywhere
 * inside is classified (canvas, command line, file tab, layout tab, Layers palette, Properties palette)
 * and the menu for that place opens. Over the canvas, while a command runs, the secondary button is
 * Enter or the menu as the user's right-click setting says (see `RightClickTracker`); text fields keep
 * the browser's own menu. In the 3D view a drag with that button slides the model and opens nothing.
 */
export function ContextMenus({ children }: { children: ReactElement }) {
  const session = useEngineSession();
  const uiStore = useUiStore();
  const engineReady = useEngineState((state) => state.status === "ready");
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
  useEffect(() => {
    if (!engineReady || !import.meta.env.PROD || !preloadAllowed()) return;
    return preloadWhenIdle([MenuBody]);
  }, [engineReady]);

  const handlePointerDown = (event: PointerEvent<HTMLElement>) => {
    if (event.button !== 2 || !(event.target instanceof Element)) return;
    if (!event.target.closest('[data-testid="canvas-host"]')) return;
    rootRef.current = event.currentTarget;
    if (tracker.press(event, is3d(session.store.getState())) === "swallow") event.stopPropagation();
  };

  const handleContextMenu = (event: MouseEvent<HTMLElement>) => {
    rootRef.current = event.currentTarget;
    void MenuBody.preload();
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
        <Suspense fallback={null}>
          <MenuBody.Component
            target={target}
            onRenameLayout={setRenaming}
            onFocusProperties={focusProperties}
          />
        </Suspense>
      </ContextMenuContent>
      {renaming === null ? null : <RenameLayoutDialog name={renaming} onClose={() => setRenaming(null)} />}
    </ContextMenu>
  );
}
