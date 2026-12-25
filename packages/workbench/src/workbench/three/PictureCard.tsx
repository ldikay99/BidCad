import { Button, Checkbox, cx, Field, Select, Slider } from "@bidcad/ui-kit";
import { useEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { coloursOf } from "./colour/colours.ts";
import { Drawn } from "./colour/LookGrid.tsx";
import {
  EXTENSIONS,
  FILE_TYPES,
  type FileType,
  fileSizeText,
  hasQuality,
  TYPE_NAMES,
  UnsupportedFileType,
} from "./fileTypes.ts";
import { renderPrefsOf } from "./renderPrefs.ts";
import { clockText, isLarge, type RenderPicture, renderQueueOf } from "./renderQueue.ts";
import { PrintedSize, usePictureNames } from "./SavePictures.tsx";

/** Whole seconds since `running` began. */
function useSeconds(running: boolean): number {
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    setSeconds(0);
    if (!running) return;
    const start = performance.now();
    const timer = setInterval(() => setSeconds(Math.floor((performance.now() - start) / 1000)), 1000);
    return () => clearInterval(timer);
  }, [running]);
  return seconds;
}

interface Written {
  key: string;
  file: Blob | null;
  error: unknown;
}

/** The finished picture as a file of the chosen type: `null` while it is being written. */
function useFile(picture: RenderPicture, type: FileType, quality: number, transparent: boolean) {
  const queue = renderQueueOf(useEngineSession());
  const [written, setWritten] = useState<Written | null>(null);
  const { result, kept, grade, dpi } = picture;
  // As the renderer wrote it.
  const ready =
    type === "png" &&
    result !== null &&
    (kept === null || (grade === result.grade && dpi === null && !transparent));
  const key = `${type} ${quality} ${transparent} ${grade}`;
  // biome-ignore lint/correctness/useExhaustiveDependencies: only these change the file, not its progress
  useEffect(() => {
    if (ready) return;
    let live = true;
    queue.file(picture, type, quality, transparent).then(
      (file) => live && setWritten({ key, file, error: null }),
      (error: unknown) => live && setWritten({ key, file: null, error }),
    );
    return () => {
      live = false;
    };
  }, [queue, ready, key, kept, result]);
  if (ready) return { file: result.blob, error: null };
  const now = written !== null && written.key === key ? written : null;
  return { file: now?.file ?? null, error: now?.error ?? null };
}

/** The type, the quality and the size of the file, and the button that saves it. */
function Download({ picture, name }: { picture: RenderPicture; name: string }) {
  const { t, locale } = useI18n();
  const prefs = renderPrefsOf(useEngineSession());
  const { type, jpegQuality, webpQuality, transparent } = useStore(
    prefs,
    useShallow((s) => ({
      type: s.fileType,
      jpegQuality: s.jpegQuality,
      webpQuality: s.webpQuality,
      transparent: s.transparent,
    })),
  );
  const quality = type === "jpeg" ? jpegQuality : type === "webp" ? webpQuality : 100;
  // The slider moves at once; the file is written when it is let go.
  const [dragged, setDragged] = useState<number | null>(null);
  const { file, error } = useFile(picture, type, quality, transparent && type !== "jpeg");
  const setQuality = (value: number) => {
    setDragged(null);
    prefs.setState(type === "webp" ? { webpQuality: value } : { jpegQuality: value });
  };
  const download = () => {
    if (file === null || picture.result === null) return;
    const url = URL.createObjectURL(file);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${name}.${EXTENSIONS[type]}`;
    a.click();
    // The browser reads the file after the click returns.
    setTimeout(() => URL.revokeObjectURL(url), 30_000);
  };
  const percent = dragged ?? quality;
  const typeLabel = (value: FileType) =>
    value === "png16" ? t("PNG, 16 bits for editing") : TYPE_NAMES[value];
  return (
    <div className="flex w-full flex-col gap-1">
      <Field label={t("File type")}>
        <Select
          aria-label={t("File type")}
          value={type}
          onValueChange={(v) => {
            setDragged(null);
            prefs.setState({ fileType: v as FileType });
          }}
          options={FILE_TYPES.filter((value) => value !== "png16" || picture.kept !== null).map((value) => ({
            value,
            label: typeLabel(value),
          }))}
          className="w-full"
        />
      </Field>
      {!hasQuality(type) ? null : (
        <Field label={t("File quality")}>
          <div className="flex items-center gap-2">
            <Slider
              label={t("File quality")}
              valueText={t("{n}%", { n: percent })}
              min={50}
              max={100}
              value={percent}
              onValueChange={setDragged}
              onValueCommit={setQuality}
              className="min-w-0 flex-1"
            />
            <span aria-hidden="true" className="w-10 text-end text-xs text-text-dim">
              {t("{n}%", { n: percent })}
            </span>
          </div>
        </Field>
      )}
      {type === "jpeg" || picture.kept === null ? null : (
        <Checkbox checked={transparent} onCheckedChange={(v) => prefs.setState({ transparent: v === true })}>
          {t("Transparent where the sky is")}
        </Checkbox>
      )}
      {error === null ? (
        <p role="status" className="text-xs text-text-dim">
          {file === null
            ? t("Writing the file…")
            : t("About {size}", { size: fileSizeText(file.size, locale) })}
        </p>
      ) : (
        <p role="alert" className="text-xs text-danger">
          {error instanceof UnsupportedFileType
            ? t("This browser cannot write {type} files.", { type: TYPE_NAMES[type] })
            : t("The file could not be written: {reason}", { reason: errorText(error) })}
        </p>
      )}
      <Button variant="primary" disabled={file === null} onClick={download}>
        {t("Download {type}", { type: TYPE_NAMES[type] })}
      </Button>
    </div>
  );
}

/** One picture of the queue: how far it is, what it looks like, and what can be done with it. */
export function PictureCard({ picture }: { picture: RenderPicture }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const queue = renderQueueOf(session);
  const [copied, setCopied] = useState<string | null>(null);
  // The first preview, and then the picture's buttons, come into sight on a short window.
  const card = useRef<HTMLLIElement>(null);
  const preview = picture.preview !== null;
  const done = picture.result !== null;
  const reveal = () => card.current?.scrollIntoView({ block: "nearest" });
  useEffect(() => {
    if (preview || done) card.current?.scrollIntoView({ block: "nearest" });
  }, [preview, done]);
  const percent = Math.round((picture.progress?.fraction ?? 0) * 100);
  const paused = picture.progress?.state === "paused";
  const preparing = picture.status === "running" && picture.progress?.state === "preparing";
  const finishing = picture.status === "running" && picture.progress?.state === "finishing";
  const prepared = picture.progress?.prepared ?? { done: 0, total: 0 };
  const readied = prepared.total > 0 ? Math.round((prepared.done / prepared.total) * 100) : null;
  const waited = useSeconds(preparing || finishing);
  /** How much of the bar is full; `null`: on its way, nobody knows how far. */
  const part = preparing ? readied : finishing ? null : percent;
  const withClock = (text: string) =>
    waited === 0 ? text : t("{what} ({time})", { what: text, time: clockText(waited * 1000) });
  const remaining = picture.progress?.remainingMs ?? null;
  const name = usePictureNames().get(picture.id) ?? "picture";
  const device = picture.device;
  // Drivers say more than one line, for those who write them.
  const refused = device?.on === "processor" ? (device.why.split("\n")[0] ?? "").slice(0, 160) : "";
  const slower = refused !== "" && picture.status === "running";
  const madeOn =
    device === null
      ? null
      : device.on === "card"
        ? device.card === ""
          ? t("Graphics card")
          : t("Graphics card: {name}", { name: device.card })
        : refused === ""
          ? t("Processor")
          : t("Processor. The graphics card could not be used: {reason}", { reason: refused });
  const copy = async () => {
    if (picture.result === null) return;
    try {
      const png = queue.file(picture, "png", 100);
      await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
      setCopied(t("Copied."));
    } catch (e) {
      setCopied(t("The picture could not be copied: {reason}", { reason: errorText(e) }));
    }
  };
  const status =
    picture.status === "queued"
      ? t("Waiting")
      : picture.status === "cancelled"
        ? t("Cancelled")
        : picture.status === "failed"
          ? (picture.error ?? t("Failed"))
          : picture.status === "done"
            ? t("{w} × {h} pixels, {n} samples", {
                w: picture.result?.width ?? 0,
                h: picture.result?.height ?? 0,
                n: new Intl.NumberFormat(locale).format(picture.result?.samples ?? 0),
              })
            : preparing
              ? withClock(
                  readied === null
                    ? t("Preparing the scene…")
                    : t("Preparing the scene: {n}%", { n: readied }),
                )
              : finishing
                ? withClock(t("Finishing…"))
                : paused
                  ? t("Paused at {n}%", { n: percent })
                  : remaining === null
                    ? t("{n}%", { n: percent })
                    : t("{n}%, {time} left", { n: percent, time: clockText(remaining) });
  return (
    <li
      ref={card}
      className="flex flex-col gap-1 rounded-bc border border-panel-border p-2"
      aria-label={picture.label}
    >
      <div className="flex items-baseline justify-between gap-2">
        <p className="truncate font-semibold">{picture.label}</p>
        <p className={picture.status === "failed" ? "text-xs text-danger" : "text-xs text-text-dim"}>
          {status}
        </p>
      </div>
      {slower ? (
        <div role="status" className="flex flex-col gap-1 rounded-bc border border-warn/60 p-2">
          <p className="text-xs">
            {t(
              "The graphics card could not make this picture, so the processor goes on with it. That takes longer: cancel it if you do not want to wait.",
            )}
          </p>
          <p className="text-xs break-words text-text-dim">{t("Reason: {reason}", { reason: refused })}</p>
        </div>
      ) : madeOn === null ? null : (
        <p className="text-xs break-words text-text-dim">{madeOn}</p>
      )}
      {picture.status === "running" ? (
        <div
          role="progressbar"
          aria-label={t("Rendering {name}", { name: picture.label })}
          aria-valuenow={part ?? undefined}
          aria-valuemin={0}
          aria-valuemax={100}
          className="h-1.5 overflow-hidden rounded bg-field-border"
        >
          {part === null ? (
            <span className="bc-loading-bar bc-loading-busy block h-full rounded-full bg-accent" />
          ) : (
            <svg
              aria-hidden="true"
              className={cx("block size-full fill-accent", preparing && "bc-loading-live")}
            >
              <rect width={`${part}%`} height="100%" />
            </svg>
          )}
        </div>
      ) : null}
      {picture.preview !== null ? (
        <figure className="relative m-0">
          <Drawn
            image={picture.preview}
            label={t("Preview of the picture")}
            className="max-h-48 w-full object-contain"
          />
          {picture.result === null ? (
            <figcaption className="absolute start-1 top-1 rounded-sm bg-chrome-alt px-1.5 text-xs font-semibold text-text">
              {t("Preview")}
            </figcaption>
          ) : null}
        </figure>
      ) : null}
      {picture.small !== null ? (
        <Drawn
          image={picture.small}
          label={t("Rendered picture: {name}", { name: picture.label })}
          className="max-h-48 w-full object-contain"
        />
      ) : picture.result !== null && !(picture.kept !== null && isLarge(picture.result)) ? (
        <img
          onLoad={reveal}
          src={picture.result.url}
          alt={t("Rendered picture: {name}", { name: picture.label })}
          className="max-h-48 w-full object-contain"
        />
      ) : null}
      {picture.result !== null && picture.dpi !== null ? (
        <PrintedSize size={picture.result} dpi={picture.dpi} />
      ) : null}
      {picture.status === "done" ? <Download picture={picture} name={name} /> : null}
      <div className="flex flex-wrap gap-1">
        {picture.status === "running" ? (
          <>
            <Button onClick={() => (paused ? queue.resume(picture.id) : queue.pause(picture.id))}>
              {paused ? t("Resume") : t("Pause")}
            </Button>
            <Button onClick={() => queue.stop(picture.id)}>{t("Stop here")}</Button>
          </>
        ) : null}
        {picture.status === "running" || picture.status === "queued" ? (
          <Button onClick={() => queue.cancel(picture.id)}>{t("Cancel")}</Button>
        ) : (
          <>
            {picture.status === "done" ? <Button onClick={() => void copy()}>{t("Copy")}</Button> : null}
            {picture.status === "done" ? (
              <Button onClick={() => queue.again(picture.id)}>{t("Again")}</Button>
            ) : null}
            {picture.kept !== null ? (
              <Button
                onClick={() => {
                  coloursOf(session).choose(picture.options.camera ?? "", picture.id);
                  session.three.setState({ panel: "colour" });
                }}
              >
                {t("Colour")}
              </Button>
            ) : null}
            <Button variant="ghost" onClick={() => queue.remove(picture.id)}>
              {t("Remove")}
            </Button>
          </>
        )}
      </div>
      {copied === null ? null : (
        <p role="status" className="text-xs text-text-dim">
          {copied}
        </p>
      )}
    </li>
  );
}
