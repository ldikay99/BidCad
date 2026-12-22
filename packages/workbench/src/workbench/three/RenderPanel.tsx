import { Button, Checkbox, cx, Field, Select } from "@bidcad/ui-kit";
import { useEffect, useId, useRef, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { NumberInput } from "../dialogs/common/NumberInput.tsx";
import { useEngineLoad } from "../dialogs/common/useEngineLoad.ts";
import { Panel3d } from "./PanelFrame3d.tsx";
import { loadScene } from "./queries.ts";
import { clockText, type RenderPicture, renderQueueOf } from "./renderQueue.ts";

export const SIZES = {
  small: [640, 360],
  hd: [1280, 720],
  fullhd: [1920, 1080],
  uhd: [3840, 2160],
  square: [1080, 1080],
} as const;
export type SizeName = keyof typeof SIZES | "custom";

export const QUALITY = { draft: 16, good: 64, best: 256 } as const;
export type Quality = keyof typeof QUALITY;

/** The size a quality starts with, until the person picks one: a draft is about 640 pixels wide. */
const QUALITY_SIZE: Readonly<Record<Quality, keyof typeof SIZES>> = {
  draft: "small",
  good: "hd",
  best: "fullhd",
};

const CURRENT = "";

function Preview({ image }: { image: ImageBitmap }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const { t } = useI18n();
  useEffect(() => {
    const canvas = ref.current;
    if (canvas === null || image.width === 0) return;
    canvas.width = image.width;
    canvas.height = image.height;
    canvas.getContext("2d")?.drawImage(image, 0, 0);
  }, [image]);
  return (
    <canvas
      ref={ref}
      role="img"
      aria-label={t("Preview of the picture")}
      className="max-h-48 w-full object-contain"
    />
  );
}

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

function Picture({ picture }: { picture: RenderPicture }) {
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
  const fileName = `${picture.label.replace(/[^\p{L}\p{N} _-]+/gu, "").trim() || "render"}.png`;
  const download = () => {
    if (picture.result === null) return;
    const a = document.createElement("a");
    a.href = picture.result.url;
    a.download = fileName;
    a.click();
  };
  const copy = async () => {
    if (picture.result === null) return;
    try {
      await navigator.clipboard.write([new ClipboardItem({ "image/png": picture.result.blob })]);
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
      {picture.preview !== null ? <Preview image={picture.preview} /> : null}
      {picture.result !== null ? (
        <img
          onLoad={reveal}
          src={picture.result.url}
          alt={t("Rendered picture: {name}", { name: picture.label })}
          className="max-h-48 w-full object-contain"
        />
      ) : null}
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
            {picture.status === "done" ? (
              <>
                <Button variant="primary" onClick={download}>
                  {t("Download PNG")}
                </Button>
                <Button onClick={() => void copy()}>{t("Copy")}</Button>
              </>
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

/** Make pictures of the model: camera, size and quality; several at once wait in a queue. */
export default function RenderPanel() {
  const { t } = useI18n();
  const session = useEngineSession();
  const queue = renderQueueOf(session);
  const pictures = useStore(queue.store, (s) => s.pictures);
  const { state } = useEngineLoad(loadScene);
  const [cameras, setCameras] = useState<readonly string[]>([CURRENT]);
  const [chosenSize, setSizeName] = useState<SizeName | null>(null);
  const [custom, setCustom] = useState({ width: 1600, height: 900 });
  const [quality, setQuality] = useState<Quality>("draft");
  const [advanced, setAdvanced] = useState(false);
  const [samples, setSamples] = useState<number | null>(null);
  const [denoise, setDenoise] = useState(true);
  const [hidden, setHidden] = useState(true);
  const widthId = useId();
  const heightId = useId();
  const samplesId = useId();
  const title = t("Render");

  if (state.status !== "ready") {
    return (
      <Panel3d title={title} wide>
        <p role={state.status === "error" ? "alert" : "status"} className="p-3 text-text-dim">
          {state.status === "loading" ? t("Loading…") : state.message}
        </p>
      </Panel3d>
    );
  }
  const names = state.data.cameras.map((c) => c.name || c.handle);
  const choices = [
    { id: CURRENT, label: t("Current view") },
    ...state.data.cameras.map((c) => ({ id: c.handle, label: c.name || c.handle })),
  ];
  const chosen = cameras.filter((id) => choices.some((c) => c.id === id));
  const sizeName = chosenSize ?? QUALITY_SIZE[quality];
  const [width, height] = sizeName === "custom" ? [custom.width, custom.height] : SIZES[sizeName];
  const empty = state.data.count === 0;
  const sizeLabels: Record<SizeName, string> = {
    small: t("Small (640 × 360)"),
    hd: t("HD (1280 × 720)"),
    fullhd: t("Full HD (1920 × 1080)"),
    uhd: t("4K (3840 × 2160)"),
    square: t("Square (1080 × 1080)"),
    custom: t("Custom size"),
  };
  const qualityLabels: Record<Quality, string> = { draft: t("Draft"), good: t("Good"), best: t("Best") };
  const qualityHints: Record<Quality, string> = {
    draft: t("A quick look, a little grainy."),
    good: t("Cleaner, and several times slower than a draft."),
    best: t("The cleanest picture. It can take a long time."),
  };
  const start = () =>
    queue.add(
      chosen.map((id) => ({
        label: choices.find((c) => c.id === id)?.label ?? id,
        options: {
          width,
          height,
          samples: samples ?? QUALITY[quality],
          denoise,
          hidden,
          ...(id === CURRENT ? {} : { camera: id }),
        },
      })),
    );

  return (
    <Panel3d title={title} wide>
      <div className="flex flex-col gap-2 p-3">
        <fieldset className="m-0 flex min-w-0 flex-col gap-1 border-0 p-0">
          <legend className="mb-1 text-xs font-semibold text-text-dim">{t("Cameras")}</legend>
          <div className="flex max-h-32 flex-col gap-1 overflow-auto">
            {choices.map((c) => (
              <Checkbox
                key={c.id}
                checked={chosen.includes(c.id)}
                onCheckedChange={(v) =>
                  setCameras(v === true ? [...chosen, c.id] : chosen.filter((x) => x !== c.id))
                }
              >
                {c.label}
              </Checkbox>
            ))}
          </div>
          {names.length === 0 ? (
            <p className="text-xs text-text-dim">{t("Keep a view as a camera to render it again later.")}</p>
          ) : null}
        </fieldset>
        <Field label={t("Size")}>
          <Select
            aria-label={t("Size")}
            value={sizeName}
            onValueChange={(v) => setSizeName(v as SizeName)}
            options={(Object.keys(sizeLabels) as SizeName[]).map((s) => ({ value: s, label: sizeLabels[s] }))}
          />
        </Field>
        {sizeName === "custom" ? (
          <>
            <Field label={t("Width (pixels)")} htmlFor={widthId}>
              <NumberInput
                id={widthId}
                integer
                min={16}
                max={16384}
                value={custom.width}
                onValueChange={(v) => setCustom((c) => ({ ...c, width: v }))}
              />
            </Field>
            <Field label={t("Height (pixels)")} htmlFor={heightId}>
              <NumberInput
                id={heightId}
                integer
                min={16}
                max={16384}
                value={custom.height}
                onValueChange={(v) => setCustom((c) => ({ ...c, height: v }))}
              />
            </Field>
          </>
        ) : null}
        <Field label={t("Quality")}>
          <Select
            aria-label={t("Quality")}
            value={quality}
            onValueChange={(v) => {
              setQuality(v as Quality);
              setSamples(null);
            }}
            options={(Object.keys(QUALITY) as Quality[]).map((q) => ({ value: q, label: qualityLabels[q] }))}
          />
        </Field>
        <p className="text-xs text-text-dim">{qualityHints[quality]}</p>
        <Button variant="ghost" aria-expanded={advanced} onClick={() => setAdvanced((v) => !v)}>
          {t("Advanced")}
        </Button>
        {advanced ? (
          <div className="flex flex-col gap-1">
            <Field label={t("Samples per pixel")} htmlFor={samplesId}>
              <NumberInput
                id={samplesId}
                integer
                min={1}
                max={65536}
                value={samples ?? QUALITY[quality]}
                onValueChange={setSamples}
              />
            </Field>
            <Checkbox checked={denoise} onCheckedChange={(v) => setDenoise(v === true)}>
              {t("Clean the grain")}
            </Checkbox>
            <Checkbox checked={hidden} onCheckedChange={(v) => setHidden(v === true)}>
              {t("Leave out what the 3D view hides")}
            </Checkbox>
          </div>
        ) : null}
        {empty ? (
          <p role="status" className="text-text-dim">
            {t("There are no 3D objects to render yet.")}
          </p>
        ) : null}
        <Button variant="primary" disabled={empty || chosen.length === 0} onClick={start}>
          {chosen.length > 1 ? t("Render {n} pictures", { n: chosen.length }) : t("Render picture")}
        </Button>
        {pictures.length === 0 ? null : (
          <ul aria-label={t("Pictures")} className="flex flex-col gap-2">
            {[...pictures].reverse().map((p) => (
              <Picture key={p.id} picture={p} />
            ))}
          </ul>
        )}
      </div>
    </Panel3d>
  );
}
