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
import { halfAt, shownSplit } from "../three/split.ts";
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
 * The place an element is in, if that has a menu. Text fields keep the browser's own (cut, copy, paste,
 * spelling); the command line has one of its own.
 */
function placeOf(element: Element): ContextTarget | null {
  const where = classifyTarget(element);
  return isEditable(element) && where?.kind !== "commandLine" ? null : where;
}

/**
 * The shortcut menus of the workbench. It wraps the workbench's root element: a secondary click anywhere
 * inside is classified (canvas, command line, file tab, layout tab, Layers palette, Properties palette)
 * and the menu for that place opens. Over the canvas, while a command runs, the secondary button is
 * Enter or the menu as the user's right-click setting says (see `RightClickTracker`); text fields keep
 * the browser's own menu. In the 3D view a drag with that button slides the model and opens nothing.
 *
 * A finger or a pen that rests opens the menu as well. The menu primitive does that by itself, without any
 * event, so the place is looked up when the finger goes down; where there is no menu none opens.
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
  const place = useRef({ x: 0, y: 0 });
  const [open, setOpen] = useState(false);
  /** What was pressed last has a menu. */
  const hasMenu = useRef(false);

  /** The view of the canvas at a point of the screen. */
  const halfUnder = ({ x, y }: { x: number; y: number }) => {
    const box = rootRef.current?.querySelector("#bc-canvas")?.getBoundingClientRect();
    return halfAt(session.store.getState(), x - (box?.left ?? 0), y - (box?.top ?? 0));
  };

  /**
   * Opens the menu at a point of the screen. The canvas cancels the system's `contextmenu` event (it has
   * no menu of its own, and the engine takes the secondary button), and the menu primitive ignores a
   * cancelled event; so the menu is opened with a new event sent to the workbench's root element.
   */
  const showMenuAt = (x: number, y: number) => {
    place.current = { x, y };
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
    if (event.pointerType !== "mouse" && event.target instanceof Element) {
      const where = placeOf(event.target);
      hasMenu.current = where !== null;
      if (where !== null) {
        void MenuBody.preload();
        setTarget(where);
      }
    }
    if (event.button !== 2 || !(event.target instanceof Element)) return;
    if (!event.target.closest('[data-testid="canvas-host"]')) return;
    rootRef.current = event.currentTarget;
    const half = halfUnder({ x: event.clientX, y: event.clientY });
    if (tracker.press(event, half === "model") === "swallow") event.stopPropagation();
  };

  const handleContextMenu = (event: MouseEvent<HTMLElement>) => {
    rootRef.current = event.currentTarget;
    void MenuBody.preload();
    hasMenu.current = resending.current;
    if (resending.current) {
      // The event sent by `showMenuAt`: it is for the canvas, and the menu primitive may take it.
      const both = shownSplit(session.store.getState()) !== null;
      setTarget(both ? { kind: "canvas", half: halfUnder(place.current) } : { kind: "canvas" });
      return;
    }
    const element = event.target;
    const where = element instanceof Element ? placeOf(element) : null;
    if (element instanceof Element && where === null && isEditable(element)) {
      event.stopPropagation();
      return;
    }
    if (where === null || where.kind === "canvas") {
      event.preventDefault();
      event.stopPropagation();
      if (where !== null && tracker.menu() === "open") showMenuAt(event.clientX, event.clientY);
      return;
    }
    hasMenu.current = true;
    setTarget(where);
  };

  const focusProperties = () => {
    const region = rootRef.current?.querySelector('[data-bc-context="properties"]');
    region?.querySelector<HTMLElement>("input, button, [tabindex]")?.focus();
  };

  return (
    <ContextMenu open={open} onOpenChange={(next) => setOpen(next && hasMenu.current)}>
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
