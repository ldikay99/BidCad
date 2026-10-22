import type { PointerEvent as EnginePointer, PointerKind } from "@bidcad/engine-client";
import { useEffect, useId, useRef } from "react";
import { activeDocument, useEngineSession, useEngineState, useFileActions } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { InputForwarder, modifiersOf, PINCH_GAIN } from "./forwarder.ts";

/** Canvases already transferred to a worker (an element can transfer its control only once). */
const transferred = new WeakSet<HTMLCanvasElement>();

function pointerEvent(kind: PointerKind, e: PointerEvent): EnginePointer {
  return {
    kind,
    x: e.offsetX,
    y: e.offsetY,
    button: e.button,
    buttons: e.buttons,
    modifiers: modifiersOf(e),
    time: e.timeStamp,
  };
}

/** WebKit's trackpad pinch (`gesturechange`), which other engines report as ctrl+wheel. */
interface GestureEvent extends UIEvent {
  readonly scale: number;
}

/**
 * The drawing canvas. Its control is transferred to the engine worker once (the worker renders; a new
 * element replaces it when a new engine needs one); this component only forwards raw input: pointer
 * moves coalesced per animation frame, presses and releases with buttons and modifiers, wheel and
 * pinch zoom, middle-button pan (the engine pans), the right button as Enter during a command. The DOM
 * cursor is hidden over the canvas: the renderer draws the crosshair. Keys pressed here are routed by
 * the workbench's focus model (typing goes to the command line).
 */
export function CanvasHost() {
  const { t } = useI18n();
  const session = useEngineSession();
  const files = useFileActions();
  const status = useEngineState((s) => s.status);
  const failure = useEngineState((s) => s.failure);
  const revision = useEngineState((s) => s.revision);
  const epoch = useEngineState((s) => s.canvasEpoch);
  const entities = useEngineState((s) => activeDocument(s)?.entities ?? 0);
  const hostRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const hintId = useId();

  // Transfer the canvas to the engine (again with each new element).
  // biome-ignore lint/correctness/useExhaustiveDependencies: `epoch` replaces the <canvas> element behind the ref.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (canvas === null || transferred.has(canvas)) return;
    if (typeof canvas.transferControlToOffscreen !== "function") return;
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

  // Pointer, wheel and pinch input.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `epoch` replaces the <canvas> element behind the ref.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (canvas === null) return;
    const forwarder = new InputForwarder({
      pointer: (e) => session.send("input.pointer", e),
      wheel: (e) => session.send("input.wheel", e),
    });
    const onMove = (e: PointerEvent) => forwarder.move(pointerEvent("move", e));
    const onDown = (e: PointerEvent) => {
      // No text selection, no middle-button autoscroll; keys pressed next are the canvas's.
      e.preventDefault();
      canvas.focus({ preventScroll: true });
      try {
        canvas.setPointerCapture(e.pointerId);
      } catch {
        // Capture is a convenience (drags that leave the canvas); input works without it.
      }
      forwarder.button(pointerEvent("down", e));
    };
    const onUp = (e: PointerEvent) => {
      if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId);
      forwarder.button(pointerEvent("up", e));
    };
    const onLeave = (e: PointerEvent) => {
      if (!canvas.hasPointerCapture(e.pointerId)) forwarder.button(pointerEvent("leave", e));
    };
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const gain = e.ctrlKey ? PINCH_GAIN : 1;
      forwarder.wheel({
        x: e.offsetX,
        y: e.offsetY,
        deltaX: e.deltaX * gain,
        deltaY: e.deltaY * gain,
        deltaMode: e.deltaMode,
        modifiers: modifiersOf(e),
      });
    };
    let lastScale = 1;
    const onGestureStart = (e: Event) => {
      e.preventDefault();
      lastScale = 1;
    };
    const onGestureChange = (e: Event) => {
      e.preventDefault();
      const scale = (e as GestureEvent).scale;
      if (!(scale > 0) || !Number.isFinite(scale)) return;
      const factor = scale / lastScale;
      lastScale = scale;
      if (factor !== 1) void session.send("view.zoom", { factor });
    };
    const block = (e: Event) => e.preventDefault();
    canvas.addEventListener("pointermove", onMove);
    canvas.addEventListener("pointerdown", onDown);
    canvas.addEventListener("pointerup", onUp);
    canvas.addEventListener("pointercancel", onUp);
    canvas.addEventListener("pointerleave", onLeave);
    canvas.addEventListener("wheel", onWheel, { passive: false });
    canvas.addEventListener("gesturestart", onGestureStart);
    canvas.addEventListener("gesturechange", onGestureChange);
    canvas.addEventListener("contextmenu", block);
    canvas.addEventListener("auxclick", block);
    return () => {
      forwarder.dispose();
      canvas.removeEventListener("pointermove", onMove);
      canvas.removeEventListener("pointerdown", onDown);
      canvas.removeEventListener("pointerup", onUp);
      canvas.removeEventListener("pointercancel", onUp);
      canvas.removeEventListener("pointerleave", onLeave);
      canvas.removeEventListener("wheel", onWheel);
      canvas.removeEventListener("gesturestart", onGestureStart);
      canvas.removeEventListener("gesturechange", onGestureChange);
      canvas.removeEventListener("contextmenu", block);
      canvas.removeEventListener("auxclick", block);
    };
  }, [session, epoch]);

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the canvas area is a drop target for drawing files (File > Open is the keyboard path).
    <div
      ref={hostRef}
      data-testid="canvas-host"
      data-engine={status}
      data-revision={revision}
      data-entities={entities}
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
        className="block size-full cursor-none touch-none select-none outline-none"
        tabIndex={0}
        role="application"
        aria-label={t("Drawing canvas")}
        aria-describedby={hintId}
      />
      <p id={hintId} hidden>
        {t("Type a command or coordinates to use the command line. Esc cancels; Enter or Space repeats.")}
      </p>
      {status === "ready" ? null : (
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
          <output className="max-w-[min(480px,90%)] rounded-bc border border-field-border bg-chrome-alt px-4 py-2 text-center text-lg text-text-dim">
            {status === "starting" ? t("Starting the drawing engine…") : null}
            {status === "recovering" ? t("Recovering the drawing…") : null}
            {status === "failed" ? t("The drawing engine could not start.") : null}
            {status === "failed" && failure !== null ? (
              <span className="mt-1 block text-ui">{failure}</span>
            ) : null}
          </output>
        </div>
      )}
    </div>
  );
}
