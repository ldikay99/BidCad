import type { PointerEvent as EnginePointer, PointerKind } from "@bidcad/engine-client";
import type { Half3d } from "@bidcad/protocol";
import { cx } from "@bidcad/ui-kit";
import { useEffect, useId, useRef, useState } from "react";
import { activeDocument, useEngineSession, useEngineState, useFileActions } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useUiStore } from "../../state/ui.ts";
import { halfAt, shownSplit } from "../three/split.ts";
import { CanvasOverlays } from "./CanvasOverlays.tsx";
import { EngineStatus, useCanvasGpu } from "./EngineStatus.tsx";
import { InputForwarder, modifiersOf, PINCH_GAIN } from "./forwarder.ts";
import { LASSO_HOLD_MS, SelectionGesture } from "./gesture.ts";
import { LoadingOverlay } from "./LoadingOverlay.tsx";
import { NudgeSender, nudgeOf, RawTouches, TouchGestures, type TouchSample } from "./touch.ts";
import { canvasCursor, DragCursor } from "./viewCursor.ts";
import { WheelKind } from "./wheel.ts";

/** Canvases already transferred to a worker (an element can transfer its control only once). */
const transferred = new WeakSet<HTMLCanvasElement>();

function pointerEvent(kind: PointerKind, e: PointerEvent): EnginePointer {
  const event: EnginePointer = {
    kind,
    x: e.offsetX,
    y: e.offsetY,
    button: e.button,
    buttons: e.buttons,
    modifiers: modifiersOf(e),
    time: e.timeStamp,
  };
  // The engine widens its pick, grip and snap reach for fingers; a mouse is the default.
  if (e.pointerType === "pen" || e.pointerType === "touch") {
    event.pointer = e.pointerType;
    event.pointerId = e.pointerId;
  }
  return event;
}

function touchSample(e: PointerEvent): TouchSample {
  return {
    id: e.pointerId,
    x: e.offsetX,
    y: e.offsetY,
    clientX: e.clientX,
    clientY: e.clientY,
    t: e.timeStamp,
  };
}

const CURSOR_CLASS: Readonly<Record<ReturnType<typeof canvasCursor>, string>> = {
  none: "cursor-none",
  grab: "cursor-grab",
  grabbing: "cursor-grabbing",
  move: "cursor-move",
  "zoom-in": "cursor-zoom-in",
  crosshair: "cursor-crosshair",
};

/** A finger replayed as the primary mouse button. */
function touchPointer(kind: PointerKind, at: TouchSample, button: number, buttons: number): EnginePointer {
  return {
    kind,
    x: at.x,
    y: at.y,
    button,
    buttons,
    modifiers: { shift: false, ctrl: false, alt: false, meta: false },
    time: at.t,
    pointer: "touch",
    pointerId: at.id,
  };
}

/** WebKit's trackpad pinch (`gesturechange`), which other engines report as ctrl+wheel. */
interface GestureEvent extends UIEvent {
  readonly scale: number;
  readonly clientX: number;
  readonly clientY: number;
}

/**
 * The drawing canvas. Its control is transferred to the engine worker once (the worker renders; a new
 * element replaces it when a new engine needs one); this component only forwards raw input: pointer
 * moves coalesced per animation frame, presses and releases with buttons and modifiers, wheel and
 * pinch zoom, middle-button pan (the engine pans), the right button as Enter during a command. Fingers
 * go through `TouchGestures`: one finger is the primary button (its press held back until it moves or
 * lifts), two fingers pinch-zoom and pan, a long press is the secondary button. The DOM cursor is hidden
 * where the renderer draws the crosshair; in the 3D view it shows what dragging does (turn, slide, zoom),
 * and two fingers on a trackpad slide the model while a wheel zooms. Keys pressed here are routed by the workbench's
 * focus model (typing goes to the command line).
 */
export function CanvasHost() {
  const { t } = useI18n();
  const session = useEngineSession();
  const uiStore = useUiStore();
  const files = useFileActions();
  const status = useEngineState((s) => s.status);
  const phase = useEngineState((s) => s.startupPhase);
  const revision = useEngineState((s) => s.revision);
  const epoch = useEngineState((s) => s.canvasEpoch);
  const entities = useEngineState((s) => activeDocument(s)?.entities ?? 0);
  const hostRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const hintId = useId();
  const gpu = useCanvasGpu();
  // The view under the pointer: with both on the canvas each has its own pointer.
  const [over, setOver] = useState<Half3d>("plan");
  const pointer = useEngineState((s) => canvasCursor(s, shownSplit(s) === null ? halfAt(s, 0, 0) : over));
  // The browser cannot hand the canvas to the engine's worker (no OffscreenCanvas transfer).
  const [untransferable, setUntransferable] = useState(false);

  // Transfer the canvas to the engine (again with each new element).
  // biome-ignore lint/correctness/useExhaustiveDependencies: `epoch` replaces the <canvas> element behind the ref.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (canvas === null || transferred.has(canvas)) return;
    if (typeof canvas.transferControlToOffscreen !== "function") {
      setUntransferable(true);
      return;
    }
    transferred.add(canvas);
    session.attachCanvas(canvas.transferControlToOffscreen());
  }, [session, epoch]);

  // Size in CSS pixels and the device pixel ratio, at most once per frame; resent to a new engine.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `epoch` replaces the <canvas> element behind the ref.
  useEffect(() => {
    const host = hostRef.current;
    if (host === null || status !== "ready") return;
    let frame: number | null = null;
    let size = { width: host.clientWidth, height: host.clientHeight };
    let sent = "";
    const flush = () => {
      frame = null;
      const dpr = window.devicePixelRatio || 1;
      const key = `${size.width}x${size.height}@${dpr}`;
      if (key === sent) return;
      sent = key;
      void session.send("input.resize", { width: size.width, height: size.height, dpr });
    };
    const schedule = () => {
      if (frame === null) frame = requestAnimationFrame(flush);
    };
    const observer = new ResizeObserver((entries) => {
      const box = entries[entries.length - 1]?.contentBoxSize[0];
      if (box) size = { width: box.inlineSize, height: box.blockSize };
      schedule();
    });
    observer.observe(host);
    // Zooming the page or moving the window to another screen changes the ratio only.
    let ratio: MediaQueryList | null = null;
    const watchRatio = () => {
      ratio?.removeEventListener("change", onRatio);
      ratio = matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
      ratio.addEventListener("change", onRatio);
    };
    const onRatio = () => {
      watchRatio();
      schedule();
    };
    watchRatio();
    schedule();
    return () => {
      observer.disconnect();
      ratio?.removeEventListener("change", onRatio);
      if (frame !== null) cancelAnimationFrame(frame);
    };
  }, [session, status, epoch]);

  // Pointer, touch, wheel and pinch input.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `epoch` replaces the <canvas> element behind the ref.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (canvas === null) return;
    const forwarder = new InputForwarder({
      pointer: (e) => session.send("input.pointer", e),
      wheel: (e) => session.send("input.wheel", e),
    });
    // Pinch zoom and two-finger pan: a zoom about the canvas centre, then a pan, one pair at a time.
    const nudges = new NudgeSender((n) =>
      Promise.all([
        n.factor === 1 ? null : session.send("view.zoom", { factor: n.factor, half: "plan" }),
        n.dx === 0 && n.dy === 0 ? null : session.send("view.pan", { dx: n.dx, dy: n.dy, half: "plan" }),
      ]),
    );
    // The selection gesture of the primary button: windows are the engine's; a press held still and
    // then dragged draws a lasso (outlined here, selected by the engine on release).
    const gesture = new SelectionGesture();
    let lassoAccepted: Promise<boolean> | null = null;
    // Fires when the press has rested for the hold time (before any drag move was handled).
    let holdTimer: ReturnType<typeof setTimeout> | null = null;
    const cursor = session.cursor;
    const wheelKind = new WheelKind();
    const dragCursor = new DragCursor(canvas, () => session.store.getState());
    const stopHold = () => {
      if (holdTimer !== null) clearTimeout(holdTimer);
      holdTimer = null;
    };
    const endLasso = () => {
      stopHold();
      gesture.cancel();
      lassoAccepted = null;
      if (cursor.getState().lasso !== null) cursor.setState({ lasso: null });
    };
    const halfOf = (at: { x: number; y: number }) => halfAt(session.store.getState(), at.x, at.y);
    // Selection windows and lassos are of the drawing: in the 3D view the engine takes the pointer alone.
    const selecting = (at: EnginePointer) => {
      const s = session.store.getState();
      if (halfOf(at) === "model") return false;
      return s.running === null || s.prompt?.accept.select === true;
    };
    // The primary button (mouse, pen, or one finger replayed as a button): selection gesture + engine.
    const primaryMove = (p: EnginePointer) => {
      cursor.setState({ pointer: { x: p.x, y: p.y } });
      if (gesture.pressed && (p.buttons & 1) !== 0) {
        const step = gesture.move({ x: p.x, y: p.y, t: p.time });
        if (step.kind === "lassoStart") {
          cursor.setState({ lasso: { points: step.points, crossing: false } });
          const accepted = session.beginLasso();
          lassoAccepted = accepted;
          void accepted.then((ok) => {
            if (!ok && lassoAccepted === accepted) endLasso();
          });
        } else if (step.kind === "lasso" && lassoAccepted !== null) {
          cursor.setState({ lasso: { points: step.points, crossing: step.crossing } });
        }
      }
      forwarder.move(p);
    };
    /** `held`: the press already rested for the lasso hold time (a finger's press is replayed late). */
    const primaryDown = (p: EnginePointer, held: boolean) => {
      cursor.setState({ pointer: { x: p.x, y: p.y } });
      if (p.button === 0 && selecting(p)) {
        gesture.down({ x: p.x, y: p.y, t: p.time });
        stopHold();
        if (held) gesture.hold();
        else {
          holdTimer = setTimeout(() => {
            holdTimer = null;
            gesture.hold();
          }, LASSO_HOLD_MS);
        }
      }
      forwarder.button(p);
    };
    const primaryUp = (p: EnginePointer) => {
      if (p.button === 0 && gesture.pressed) {
        const accepted = lassoAccepted;
        const end = gesture.up({ x: p.x, y: p.y, t: p.time });
        endLasso();
        if (end.kind === "lasso" && accepted !== null) {
          const shift = p.modifiers.shift;
          void accepted.then((ok) => (ok ? session.lasso(end.points, end.crossing, shift) : undefined));
        }
      }
      forwarder.button(p);
    };
    // A long press is the secondary button: the shortcut menu, or Enter during a command unless the
    // right-click setting always shows the menu (the menu applies that setting to the event too).
    const longPress = (at: TouchSample) => {
      if (session.store.getState().running !== null && uiStore.getState().rightClick !== "menu") {
        void session.submit("");
        return;
      }
      const init = { bubbles: true, cancelable: true, clientX: at.clientX, clientY: at.clientY, button: 2 };
      canvas.dispatchEvent(
        typeof PointerEvent === "function"
          ? new PointerEvent("contextmenu", { ...init, pointerType: "touch", pointerId: at.id })
          : new MouseEvent("contextmenu", init),
      );
    };
    const touches = new TouchGestures({
      press: (at, held) => primaryDown(touchPointer("down", at, 0, 1), held),
      drag: (at) => primaryMove(touchPointer("move", at, -1, 1)),
      release: (at) => primaryUp(touchPointer("up", at, 0, 0)),
      abort: (at) => {
        endLasso();
        primaryUp(touchPointer("up", at, 0, 0));
      },
      pinch: (step) => {
        const plan = shownSplit(session.store.getState())?.plan;
        nudges.push(
          nudgeOf(step, plan ?? { x: 0, y: 0, width: canvas.clientWidth, height: canvas.clientHeight }),
        );
      },
      longPress,
    });

    // In the 3D view the engine reads the fingers itself: turn with one, pan and pinch with two.
    const fingers = new RawTouches({
      send: (kind, at) => {
        const button = kind === "move" || kind === "leave" ? -1 : 0;
        const event = touchPointer(kind, at, button, kind === "down" || kind === "move" ? 1 : 0);
        if (kind === "move") forwarder.move(event);
        else forwarder.button(event);
      },
      longPress,
    });

    // The first finger says which view they are for, until all are up.
    let fingersIn: Half3d = "plan";
    const onMove = (e: PointerEvent) => {
      if (e.pointerType !== "touch" && e.buttons === 0) setOver(halfOf({ x: e.offsetX, y: e.offsetY }));
      if (fingers.has(e.pointerId)) fingers.move(touchSample(e));
      else if (e.pointerType === "touch") touches.move(touchSample(e));
      else {
        dragCursor.move(e);
        primaryMove(pointerEvent("move", e));
      }
    };
    const onDown = (e: PointerEvent) => {
      // No text selection, no middle-button autoscroll; keys pressed next are the canvas's.
      e.preventDefault();
      canvas.focus({ preventScroll: true });
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch {
        // Capture is a convenience (drags that leave the canvas); input works without it.
      }
      // Fingers go through the touch gestures: a second finger must be able to cancel the first.
      if (e.pointerType === "touch") {
        if (e.isPrimary) {
          touches.reset();
          fingers.reset();
          fingersIn = halfOf({ x: e.offsetX, y: e.offsetY });
        }
        if (fingersIn === "model") fingers.down(touchSample(e));
        else touches.down(touchSample(e));
      } else {
        dragCursor.down(e);
        primaryDown(pointerEvent("down", e), false);
      }
    };
    const onUp = (e: PointerEvent) => {
      if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId);
      dragCursor.end();
      if (fingers.has(e.pointerId)) fingers.up(touchSample(e));
      else if (e.pointerType === "touch") touches.up(touchSample(e));
      else primaryUp(pointerEvent("up", e));
    };
    const onCancel = (e: PointerEvent) => {
      if (e.pointerType === "touch") {
        if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId);
        if (fingers.has(e.pointerId)) fingers.cancel(touchSample(e));
        else touches.cancel(touchSample(e));
        return;
      }
      endLasso();
      onUp(e);
    };
    const onLeave = (e: PointerEvent) => {
      if (!canvas.hasPointerCapture(e.pointerId)) {
        cursor.setState({ pointer: null });
        forwarder.button(pointerEvent("leave", e));
      }
    };
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      // Read before the deltas: Firefox then reports a wheel in lines, which tells it from fingers.
      const deltaMode = e.deltaMode;
      const trackpad = wheelKind.trackpad(e) && halfOf({ x: e.offsetX, y: e.offsetY }) === "model";
      const gain = e.ctrlKey ? PINCH_GAIN : 1;
      forwarder.wheel({
        x: e.offsetX,
        y: e.offsetY,
        deltaX: e.deltaX * gain,
        deltaY: e.deltaY * gain,
        deltaMode,
        modifiers: modifiersOf(e),
        ...(trackpad ? { trackpad } : {}),
      });
    };
    let lastScale = 1;
    let pinched: Half3d = "plan";
    const onGestureStart = (e: Event) => {
      e.preventDefault();
      lastScale = 1;
      const { clientX, clientY } = e as GestureEvent;
      const box = canvas.getBoundingClientRect();
      pinched = halfOf({ x: clientX - box.left, y: clientY - box.top });
    };
    const onGestureChange = (e: Event) => {
      e.preventDefault();
      const scale = (e as GestureEvent).scale;
      if (!(scale > 0) || !Number.isFinite(scale)) return;
      const factor = scale / lastScale;
      lastScale = scale;
      if (factor !== 1) void session.send("view.zoom", { factor, half: pinched });
    };
    const block = (e: Event) => e.preventDefault();
    canvas.addEventListener("pointermove", onMove);
    canvas.addEventListener("pointerdown", onDown);
    canvas.addEventListener("pointerup", onUp);
    canvas.addEventListener("pointercancel", onCancel);
    canvas.addEventListener("pointerleave", onLeave);
    canvas.addEventListener("wheel", onWheel, { passive: false });
    canvas.addEventListener("gesturestart", onGestureStart);
    canvas.addEventListener("gesturechange", onGestureChange);
    canvas.addEventListener("contextmenu", block);
    canvas.addEventListener("auxclick", block);
    return () => {
      forwarder.dispose();
      touches.reset();
      fingers.reset();
      nudges.dispose();
      canvas.removeEventListener("pointermove", onMove);
      canvas.removeEventListener("pointerdown", onDown);
      canvas.removeEventListener("pointerup", onUp);
      canvas.removeEventListener("pointercancel", onCancel);
      endLasso();
      canvas.removeEventListener("pointerleave", onLeave);
      canvas.removeEventListener("wheel", onWheel);
      canvas.removeEventListener("gesturestart", onGestureStart);
      canvas.removeEventListener("gesturechange", onGestureChange);
      canvas.removeEventListener("contextmenu", block);
      canvas.removeEventListener("auxclick", block);
    };
  }, [session, uiStore, epoch]);

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the canvas area is a drop target for drawing files (File > Open is the keyboard path).
    <div
      ref={hostRef}
      data-testid="canvas-host"
      data-engine={status}
      data-engine-phase={phase}
      data-revision={revision}
      data-entities={entities}
      data-gpu={gpu.state ?? undefined}
      data-gpu-backend={gpu.backend ?? undefined}
      className="absolute inset-0 bg-canvas"
      onDragOver={(event) => {
        if (!event.dataTransfer.types.includes("Files")) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = "copy";
      }}
      onDrop={(event) => {
        if (event.dataTransfer.files.length === 0) return;
        event.preventDefault();
        void files.openFiles([...event.dataTransfer.files]);
      }}
    >
      {/* biome-ignore lint/a11y/noInteractiveElementToNoninteractiveRole: the canvas is an application surface that takes keyboard and pointer input. */}
      <canvas
        key={epoch}
        ref={canvasRef}
        id="bc-canvas"
        className={cx("block size-full touch-none select-none outline-none", CURSOR_CLASS[pointer])}
        tabIndex={0}
        role="application"
        aria-label={t("Drawing canvas")}
        aria-describedby={hintId}
      />
      <CanvasOverlays />
      <p id={hintId} hidden>
        {t("Type a command or coordinates to use the command line. Esc cancels; Enter or Space repeats.")}
      </p>
      <LoadingOverlay />
      <EngineStatus canvasFailed={untransferable || gpu.failed} />
    </div>
  );
}
