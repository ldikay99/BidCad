import { Button, IconButton } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { type PastPicture, pictureHistoryOf } from "./pictureHistory.ts";
import { drawingOf } from "./renderQueue.ts";

function Thumb({ blob }: { blob: Blob | null }) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (blob === null) return;
    const made = URL.createObjectURL(blob);
    setUrl(made);
    return () => URL.revokeObjectURL(made);
  }, [blob]);
  return url === null ? (
    <span aria-hidden="true" className="h-12 w-20 shrink-0 rounded-sm bg-field" />
  ) : (
    <img src={url} alt="" className="h-12 w-20 shrink-0 rounded-sm object-contain" />
  );
}

/** The last pictures of this drawing. They are kept in the browser, small, and not in the drawing. */
export function PastPictures() {
  const { t, locale } = useI18n();
  const history = pictureHistoryOf(useEngineSession());
  const drawing = useEngineState(drawingOf);
  const all = useStore(history.store, (s) => s.pictures);
  const [open, setOpen] = useState(false);
  const mine = all.filter((p) => p.drawing === drawing);
  if (mine.length === 0) return null;
  const when = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });
  const about = (p: PastPicture) =>
    t("{w} × {h}, {n} samples", {
      w: p.width,
      h: p.height,
      n: new Intl.NumberFormat(locale).format(p.samples),
    });
  return (
    <section className="flex flex-col gap-1">
      <Button variant="ghost" aria-expanded={open} onClick={() => setOpen((v) => !v)}>
        {t("Last pictures ({n})", { n: mine.length })}
      </Button>
      {open ? (
        <>
          <ul aria-label={t("Last pictures")} className="m-0 flex list-none flex-col gap-1 p-0">
            {mine.map((p) => (
              <li key={p.id} aria-label={p.label} className="flex items-center gap-2">
                <Thumb blob={p.thumb} />
                <div className="min-w-0 flex-1">
                  <p className="truncate text-ui">{p.label}</p>
                  <p className="truncate text-xs text-text-dim">{when.format(p.at)}</p>
                  <p className="truncate text-xs text-text-dim">{about(p)}</p>
                </div>
                <Button onClick={() => history.again(p)}>{t("Again")}</Button>
                <IconButton
                  icon="close"
                  label={t("Forget this picture: {name}", { name: p.label })}
                  onClick={() => void history.forget(p.id)}
                />
              </li>
            ))}
          </ul>
          <p className="text-xs text-text-dim">{t("Kept in this browser, not in the drawing.")}</p>
        </>
      ) : null}
    </section>
  );
}
