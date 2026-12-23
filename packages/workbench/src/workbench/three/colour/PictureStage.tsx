import { type KeyboardEvent, type PointerEvent, useEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { coloursOf, lightOf } from "./colours.ts";
import { gradeText } from "./grades.ts";

/** The picture of a grade in a canvas, always the newest one asked for. */
function useShown(place: string, light: number | null, grade: string | null) {
  const colours = coloursOf(useEngineSession());
  const ref = useRef<HTMLCanvasElement>(null);
  const [error, setError] = useState(false);
  useEffect(() => {
    if (light === null || grade === null) return;
    let live = true;
    const box = ref.current?.getBoundingClientRect();
    const side = Math.ceil(Math.max(box?.width ?? 0, box?.height ?? 0) * devicePixelRatio);
    colours.queue.darkroom.show(light, grade, place, { side }).then(
      (image) => {
        const canvas = ref.current;
        if (image === null) return;
        if (!live || canvas === null) {
          image.close();
          return;
        }
        if (canvas.width !== image.width) canvas.width = image.width;
        if (canvas.height !== image.height) canvas.height = image.height;
        // The canvas takes the picture over: nothing is copied.
        canvas.getContext("bitmaprenderer")?.transferFromImageBitmap(image);
        setError(false);
      },
      () => live && setError(true),
    );
    return () => {
      live = false;
    };
  }, [colours, place, light, grade]);
  return { ref, error };
}

/** The line between before and after, moved with the pointer or the arrow keys. */
function CompareLine({ at, onMove }: { at: number; onMove: (at: number) => void }) {
  const { t } = useI18n();
  const move = (e: PointerEvent<HTMLElement>) => {
    const box = e.currentTarget.parentElement?.getBoundingClientRect();
    if (box === undefined || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
    onMove(Math.min(1, Math.max(0, (e.clientX - box.left) / box.width)));
  };
  const key = (e: KeyboardEvent) => {
    const step = { ArrowLeft: -0.02, ArrowRight: 0.02, Home: -1, End: 1 }[e.key];
    if (step === undefined) return;
    e.preventDefault();
    onMove(Math.min(1, Math.max(0, at + step)));
  };
  const tag = "absolute top-2 rounded-sm bg-chrome-alt/90 px-1.5 py-0.5 text-xs whitespace-nowrap";
  return (
    <span
      role="slider"
      tabIndex={0}
      aria-label={t("Line between before and after")}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(at * 100)}
      onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
      onPointerMove={move}
      onKeyDown={key}
      style={{ left: `${at * 100}%` }}
      className="absolute inset-y-0 flex w-8 -translate-x-1/2 cursor-ew-resize touch-none justify-center"
    >
      <span className="h-full w-0.5 bg-accent shadow-[0_0_0_0.5px_var(--bc-overlay)]" />
      <span className="absolute top-1/2 size-5 -translate-y-1/2 rounded-full border-2 border-accent bg-panel" />
      <span className={`${tag} end-5`}>{t("Before")}</span>
      <span className={`${tag} start-5`}>{t("After")}</span>
    </span>
  );
}

/** The finished picture over the drawing while its colour is changed: the palette stays beside it. */
export default function PictureStage() {
  const { t } = useI18n();
  const colours = coloursOf(useEngineSession());
  const state = useStore(colours.store);
  const pictures = useStore(colours.queue.store, (s) => s.pictures);
  const picture = pictures.find((p) => p.id === state.picture) ?? null;
  const light = picture === null ? null : lightOf(state, pictures);
  const [at, setAt] = useState(0.5);
  const after = useShown("after", light, light === null ? null : gradeText(state.draft ?? state.grade));
  const before = useShown("before", light, state.compare ? "" : null);
  if (picture === null || light === null || !state.ready) return null;
  const { width = 1, height = 1 } = picture.result ?? {};
  return (
    <figure
      data-testid="picture-stage"
      className="absolute inset-0 z-(--bc-z-dock) m-0 flex items-center justify-center bg-chrome p-2 max-sm:bottom-[70%] sm:ps-[21rem]"
    >
      <div
        className="relative max-h-full max-w-full overflow-hidden"
        style={{
          aspectRatio: `${width} / ${height}`,
          width: width >= height ? "100%" : undefined,
          height: width >= height ? undefined : "100%",
        }}
      >
        <canvas
          ref={after.ref}
          role="img"
          aria-label={t("Rendered picture: {name}", { name: picture.label })}
          className="absolute inset-0 size-full object-contain"
        />
        {state.compare ? (
          <>
            <canvas
              ref={before.ref}
              role="img"
              aria-label={t("Before")}
              style={{ clipPath: `inset(0 ${(1 - at) * 100}% 0 0)` }}
              className="absolute inset-0 size-full object-contain"
            />
            <CompareLine at={at} onMove={setAt} />
          </>
        ) : null}
      </div>
      {after.error ? (
        <p role="alert" className="absolute bottom-3 rounded-bc bg-chrome-alt px-2 py-1 text-xs text-danger">
          {t("The colours of this picture can no longer change: render it again.")}
        </p>
      ) : null}
    </figure>
  );
}
