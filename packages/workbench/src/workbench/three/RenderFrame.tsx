import { useEffect, useRef } from "react";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { tallerThanView } from "./renderFormats.ts";
import { chosenPicture, renderPrefsOf } from "./renderPrefs.ts";

/**
 * The part of the 3D view the picture will hold, over the canvas while the Render palette is open: the
 * rest is dimmed. It never takes the pointer, so turning the view works through it. It also tells the
 * palette the size of the view.
 *
 * The picture is as wide as the view (see `renderFormats.ts`), so the frame is a box of the picture's
 * shape, as wide as the canvas and centred on it; the parts of a taller one that lie beyond the canvas
 * are cut off here.
 */
export default function RenderFrame({ shown }: { shown: boolean }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const prefs = renderPrefsOf(session);
  const layer = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const node = layer.current;
    if (node === null) return;
    const observer = new ResizeObserver(([entry]) => {
      const box = entry?.contentRect;
      if (box !== undefined) prefs.setState({ view: { width: box.width, height: box.height } });
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [prefs]);
  const { width, height, taller, thirds, current } = useStore(
    prefs,
    useShallow((s) => {
      const { size } = chosenPicture(s);
      return {
        width: size.width,
        height: size.height,
        taller: s.view !== null && tallerThanView(size, s.view),
        thirds: s.thirds,
        current: s.cameras.includes(""),
      };
    }),
  );
  // The accent shows on the light and the dark parts of a view alike.
  const line = "absolute bg-accent/70 shadow-[0_0_0_0.5px_var(--bc-overlay)]";
  return (
    <div
      ref={layer}
      aria-hidden="true"
      data-testid="render-frame-layer"
      className="pointer-events-none absolute inset-0 overflow-hidden"
    >
      {shown && current ? (
        <>
          <div
            data-testid="render-frame"
            style={{ aspectRatio: `${width} / ${height}` }}
            className="absolute inset-x-0 top-1/2 -translate-y-1/2 shadow-[0_0_0_100vmax_var(--bc-overlay)] outline outline-1 -outline-offset-1 outline-accent"
          >
            {thirds ? (
              <>
                <span data-third className={`${line} inset-y-0 left-1/3 w-px`} />
                <span data-third className={`${line} inset-y-0 left-2/3 w-px`} />
                <span data-third className={`${line} inset-x-0 top-1/3 h-px`} />
                <span data-third className={`${line} inset-x-0 top-2/3 h-px`} />
              </>
            ) : null}
          </div>
          {taller ? (
            // Beside the palette on a wide window, and clear of the view cube.
            <div className="absolute inset-x-0 top-14 flex justify-center ps-2 pe-20 lg:ps-[27rem] lg:pe-28">
              <p className="rounded-bc bg-chrome-alt/90 px-2 py-0.5 text-center text-xs text-text">
                {t("The picture goes on above and below")}
              </p>
            </div>
          ) : null}
        </>
      ) : null}
    </div>
  );
}
