import { type RefObject, useEffect } from "react";
import { activeDocument, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useUiStore } from "../../state/ui.ts";

/**
 * Tells the engine the canvas size in CSS pixels and the device pixel ratio, at most once per frame, and
 * again to a new engine (`epoch`).
 *
 * A panel that opens or closes leaves the drawing as it was looked at: the engine keeps the centre and the
 * height of the view, so when the canvas changes height without the window doing so the view is scaled back.
 * Until the engine has drawn the new size the old picture is shown undistorted.
 */
export function useCanvasSize(
  host: RefObject<HTMLDivElement | null>,
  canvas: RefObject<HTMLCanvasElement | null>,
  epoch: number,
): void {
  const session = useEngineSession();
  const ui = useUiStore();
  const status = useEngineState((s) => s.status);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `epoch` replaces the <canvas> element behind the ref.
  useEffect(() => {
    const element = host.current;
    if (element === null || status !== "ready") return;
    let frame: number | null = null;
    let size = { width: element.clientWidth, height: element.clientHeight };
    let sent = "";
    let drawn = { width: 0, height: 0 };
    let windowSize = "";
    let panels = "";
    /** What of the interface is open: a change of it is what moves the edges of the canvas. */
    const arrangement = () => {
      const { regions, onlyDrawing, toolsNarrow } = ui.getState();
      return JSON.stringify([regions, onlyDrawing, toolsNarrow, session.store.getState().historyExpanded]);
    };
    const flush = () => {
      frame = null;
      const dpr = window.devicePixelRatio || 1;
      const key = `${size.width}x${size.height}@${dpr}`;
      if (key === sent) return;
      sent = key;
      const nowWindow = `${window.innerWidth}x${window.innerHeight}`;
      const nowPanels = arrangement();
      const byPanels = nowWindow === windowSize && nowPanels !== panels;
      const before = drawn.height;
      drawn = size;
      windowSize = nowWindow;
      panels = nowPanels;
      void session.send("input.resize", { width: size.width, height: size.height, dpr });
      if (byPanels && before > 0 && size.height > 0 && size.height !== before) {
        if (activeDocument(session.store.getState()) === null) return;
        // In order behind the resize, so no frame is drawn between the two.
        void session.send("view.zoom", { factor: before / size.height, half: "plan" });
      }
    };
    const schedule = () => {
      if (frame === null) frame = requestAnimationFrame(flush);
    };
    const observer = new ResizeObserver((entries) => {
      const box = entries[entries.length - 1]?.contentBoxSize[0];
      if (box) size = { width: box.inlineSize, height: box.blockSize };
      // Runs before this layout is painted: the old picture keeps its shape, whole in a larger canvas
      // and cut at the edges of a smaller one.
      const picture = canvas.current;
      if (picture !== null) {
        const larger = size.width >= drawn.width && size.height >= drawn.height;
        picture.style.objectFit = larger ? "contain" : "cover";
      }
      schedule();
    });
    observer.observe(element);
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
  }, [session, ui, status, epoch]);
}
