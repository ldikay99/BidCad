import {
  type Container,
  stepOptions,
  VIDEO_STEPS,
  VideoError,
  type VideoOptions,
  type VideoQuality,
  type VideoStep,
} from "@bidcad/engine-client";
import { Button, Field, IconButton, Select } from "@bidcad/ui-kit";
import { useEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { pushHistory, useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { readCanvasTheme } from "../../state/canvasTheme.ts";
import { errorText } from "../dialogs/common/errors.ts";
import { fileSizeText } from "./fileTypes.ts";
import { canTurn, pixels, type Resolution, resolutionsFor, resolutionValue } from "./renderFormats.ts";
import { MAKE_WITH, type MakeWith, renderPrefsOf } from "./renderPrefs.ts";
import { shapeDetail, shapeName, TILES, tileValue } from "./shapeLabels.ts";
import { TourVideoCard } from "./TourVideoCard.tsx";
import type { Tour } from "./tourData.ts";
import { type VideoFormat, videoFormat } from "./tourFormat.ts";
import {
  CONTAINERS,
  FPS,
  type Fps,
  SHUTTERS,
  type Shutter,
  timeOf,
  tourPrefsOf,
  usualResolution,
  videoSize,
  workOf,
} from "./tourPrefs.ts";
import { chooseVideoFile, isRunning, longTime, tourVideosOf } from "./tourVideos.ts";

/** Samples of each pixel of a realistic image: the images of a video help each other, so few are enough. */
const SAMPLES = 2;

/** Names of formats are the same in every language. */
const KINDS: Readonly<Record<Container, string>> = { mp4: "MP4", webm: "WebM" };
/** The motion blur the quality has. */
const USUAL = "usual";
/** The person may go through the qualities: only the one they stay with is tried, ms. */
const SETTLED = 600;

/** Make a few images of the chosen step, once, to know how long a video takes here: busy while it does, and why it could not. */
function useMeasured(tour: Tour, step: VideoStep, ready: boolean, options: () => VideoOptions) {
  const session = useEngineSession();
  const { t } = useI18n();
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<{ error: unknown } | null>(null);
  const latest = useRef({ options, t });
  latest.current = { options, t };
  // A realistic image may take minutes: it is made when the person asks for the video.
  const wanted = ready && tour.seconds > 0 && step !== "realistic";
  useEffect(() => {
    const videos = tourVideosOf(session);
    if (!wanted || videos.isMeasured(tour.handle, step)) return;
    const abort = new AbortController();
    const wait = setTimeout(() => {
      setBusy(true);
      videos
        .estimate(latest.current.options(), step, abort.signal)
        // Without a time the choices are as good, but the person knows why there is none.
        .catch((error: unknown) => {
          if (abort.signal.aborted) return;
          setFailure({ error });
          const { t } = latest.current;
          const text = t("The time of the video could not be told: {error}", { error: errorText(error) });
          pushHistory(session.store, [{ text, kind: "error" }]);
        })
        .finally(() => {
          if (!abort.signal.aborted) setBusy(false);
        });
    }, SETTLED);
    return () => {
      clearTimeout(wait);
      abort.abort();
      setBusy(false);
      setFailure(null);
    };
  }, [session, wanted, tour.handle, step]);
  return { busy, failure };
}

/** The videos made so far, the newest first, and under them the choices of one of `tour`. */
export function TourVideo({ tour }: { tour: Tour | null }) {
  const { t } = useI18n();
  const videos = tourVideosOf(useEngineSession());
  const made = useStore(videos.store, (s) => s.videos);
  return (
    <>
      {made.length === 0 ? null : (
        <ul aria-label={t("Videos")} className="flex flex-col gap-2">
          {[...made].reverse().map((v) => (
            <TourVideoCard key={v.id} video={v} />
          ))}
        </ul>
      )}
      {tour === null ? null : <Choices tour={tour} below={made.length > 0} />}
    </>
  );
}

/** `below`: a video stands over them, which is what one looks at. */
function Choices({ tour, below }: { tour: Tour; below: boolean }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const prefs = tourPrefsOf(session);
  const videos = tourVideosOf(session);
  const working = useStore(videos.store, (s) => s.videos.some(isRunning));
  const { custom, view } = useStore(
    renderPrefsOf(session),
    useShallow((s) => ({ custom: s.custom, view: s.view })),
  );
  const s = useStore(prefs);
  const root = useRef<HTMLElement>(null);
  const wanted = s.resolution ?? usualResolution(s.step);
  const { size, resolution, fits } = videoSize({ ...s, resolution: wanted }, custom, view);
  const frames = Math.max(1, Math.round(tour.seconds * s.fps));
  const [format, setFormat] = useState<VideoFormat | null>(null);
  const { width, height } = size;
  useEffect(() => {
    let live = true;
    setFormat(null);
    if (!fits) return;
    void videoFormat({ width, height, fps: s.fps, quality: s.quality }, s.container).then(
      (f) => live && setFormat(f),
    );
    return () => {
      live = false;
    };
  }, [width, height, fits, s.fps, s.quality, s.container]);
  // It opens below the stops, and what the browser can make comes a moment later, above the button.
  const known = useRef(false);
  useEffect(() => {
    if (known.current) return;
    known.current = format !== null;
    if (below) return;
    // (A promise in some browsers, which an effect must not return.)
    root.current?.scrollIntoView({ block: "nearest" });
  }, [format, below]);

  const qualities: Record<VideoQuality, string> = {
    small: t("Small file"),
    good: t("Good"),
    best: t("Best"),
  };
  const steps: Record<VideoStep, string> = {
    draft: t("Draft"),
    fast: t("Fast"),
    high: t("High"),
    realistic: t("Realistic"),
  };
  const about: Record<VideoStep, string> = {
    draft: t(
      "To see the way of the camera, in the style of the 3D view. Without patterns of materials, shadows, reflections, soft light and blur.",
    ),
    fast: t(
      "Colours, materials and shadows, in the style of the 3D view. Without dark corners, glow, motion blur, real reflections and light from walls.",
    ),
    high: t("All that the 3D view can show, in its style. Without real reflections and light from walls."),
    realistic: t(
      "Every image is rendered with real light. Slow: one is made first to know how long all take.",
    ),
  };
  const devices: Record<MakeWith, string> = {
    auto: t("Automatic"),
    card: t("Graphics card"),
    processor: t("Processor"),
  };
  const shutters: Record<Shutter, string> = {
    0: t("Off"),
    0.25: t("A little"),
    0.5: t("As in films"),
    1: t("Much"),
  };
  const sizeLabel = (r: Resolution) => {
    const p = pixels({ shape: s.shape, turned: s.turned, custom, view }, r);
    const values = { w: p.width, h: p.height, n: resolutionValue(r) };
    return r.startsWith("d") ? t("{n} dpi ({w} × {h})", values) : t("{n}p ({w} × {h})", values);
  };
  const number = new Intl.NumberFormat(locale);
  const usual = stepOptions(s.step);
  const options = () => ({
    tour: tour.handle,
    ...size,
    fps: s.fps,
    quality: s.quality,
    container: s.container,
    ...usual,
    motionBlur: s.shutter ?? usual.motionBlur,
    samples: SAMPLES,
    device: s.device,
    ...(root.current ? { theme: readCanvasTheme(root.current) } : {}),
  });
  const measured = useMeasured(tour, s.step, format?.container != null && !working, options);
  const time = timeOf(s, s.step, frames, workOf(size));
  const whyNoTime = (error: unknown) => {
    const code = error instanceof VideoError ? error.code : null;
    if (code === "gpu")
      return t(
        "How long it takes is not known: the graphics card could not make the first images. You can still export the video.",
      );
    if (code === "unsupported" || code === "encoder")
      return t(
        "How long it takes is not known: this browser could not write the first images. You can still export the video.",
      );
    return t(
      "How long it takes is not known: making a few images first did not work. You can still export the video.",
    );
  };
  const start = async () => {
    if (format?.container == null) return;
    // A realistic one asks for the file once the person knows how long it takes.
    if (s.step === "realistic") {
      videos.add(tour.name, options(), s.step);
      return;
    }
    const to = await chooseVideoFile(session, tour.name, format.container, t("Video"));
    if (to !== "cancelled") videos.add(tour.name, { ...options(), file: to.file }, s.step);
  };

  return (
    <section ref={root} aria-label={t("Video of the tour")} className="flex flex-col gap-2">
      <Field label={t("Quality")}>
        <Select
          aria-label={t("Quality")}
          value={s.step}
          onValueChange={(v) => prefs.setState({ step: v as VideoStep })}
          options={VIDEO_STEPS.map((step) => {
            const at = videoSize({ ...s, resolution: s.resolution ?? usualResolution(step) }, custom, view);
            const ms = timeOf(s, step, frames, workOf(at.size));
            const label = steps[step];
            return {
              value: step,
              label:
                ms === null ? label : t("{name}, about {time}", { name: label, time: longTime(ms, locale) }),
            };
          })}
          className="w-full"
        />
      </Field>
      <p className="text-xs text-text-dim">{about[s.step]}</p>
      <Field label={t("Shape")}>
        <div className="flex items-center gap-1">
          <Select
            aria-label={t("Shape")}
            value={tileValue(s.shape, s.turned)}
            onValueChange={(v) => {
              const tile = TILES.find((x) => x.value === v);
              if (tile) prefs.setState({ shape: tile.shape, turned: tile.turned });
            }}
            options={TILES.map((x) => {
              const turned = x.shape === s.shape ? s.turned : x.turned;
              return {
                value: x.value,
                label: `${shapeName(t, x.shape, x.shape === "wide" ? x.turned : turned)} (${shapeDetail(t, x.shape, x.shape === "wide" ? x.turned : turned)})`,
              };
            })}
            className="min-w-0 flex-1"
          />
          <IconButton
            icon="rotate"
            label={t("Turn the shape round")}
            disabled={!canTurn(s.shape) || s.shape === "custom"}
            onClick={() => prefs.setState({ turned: !s.turned })}
          />
        </div>
      </Field>
      {s.shape === "custom" ? (
        <p className="text-xs text-text-dim">{t("The own size of the Render palette is used.")}</p>
      ) : (
        <Field label={t("Size")}>
          <Select
            aria-label={t("Size")}
            value={resolution}
            onValueChange={(v) => prefs.setState({ resolution: v as Resolution })}
            options={resolutionsFor(s.shape).map((r) => ({ value: r, label: sizeLabel(r) }))}
            className="w-full"
          />
        </Field>
      )}
      <Field label={t("Images a second")}>
        <Select
          aria-label={t("Images a second")}
          value={String(s.fps)}
          onValueChange={(v) => prefs.setState({ fps: Number(v) as Fps })}
          options={FPS.map((v) => ({ value: String(v), label: number.format(v) }))}
          className="w-full"
        />
      </Field>
      <Field label={t("File type")}>
        <Select
          aria-label={t("File type")}
          value={s.container}
          onValueChange={(v) => prefs.setState({ container: v as Container })}
          options={CONTAINERS.map((v) => ({ value: v, label: KINDS[v] }))}
          className="w-full"
        />
      </Field>
      <details className="rounded-bc border border-panel-border px-2 py-1">
        <summary className="cursor-default font-semibold">{t("More")}</summary>
        <div className="flex flex-col gap-2 py-2">
          {s.step === "realistic" ? (
            <Field label={t("Make with")}>
              <Select
                aria-label={t("Make with")}
                value={s.device}
                onValueChange={(v) => prefs.setState({ device: v as MakeWith })}
                options={MAKE_WITH.map((value) => ({ value, label: devices[value] }))}
                className="w-full"
              />
            </Field>
          ) : null}
          <Field label={t("Motion blur")}>
            <Select
              aria-label={t("Motion blur")}
              value={s.shutter === null ? USUAL : String(s.shutter)}
              onValueChange={(v) => prefs.setState({ shutter: v === USUAL ? null : (Number(v) as Shutter) })}
              options={[
                { value: USUAL, label: t("As the quality has it") },
                ...SHUTTERS.map((v) => ({ value: String(v), label: shutters[v] })),
              ]}
              className="w-full"
            />
          </Field>
          <Field label={t("File quality")}>
            <Select
              aria-label={t("File quality")}
              value={s.quality}
              onValueChange={(v) => prefs.setState({ quality: v as VideoQuality })}
              options={(Object.keys(qualities) as VideoQuality[]).map((q) => ({
                value: q,
                label: qualities[q],
              }))}
              className="w-full"
            />
          </Field>
        </div>
      </details>
      <p role="status" className="text-xs text-text-dim" data-testid="video-summary">
        {t("{w} × {h} pixels, {n} images", { w: width, h: height, n: number.format(frames) })}
        {format?.container
          ? `. ${t("{kind}, up to about {size}", {
              kind: format.name,
              size: fileSizeText((format.bitrate / 8) * tour.seconds, locale),
            })}`
          : null}
        {time === null ? null : `. ${t("About {time} to make", { time: longTime(time, locale) })}`}
        {measured.busy ? `. ${t("Making a few images to know how long it takes…")}` : null}
      </p>
      {time === null && measured.failure ? (
        <p role="status" className="text-xs text-text-dim" data-testid="video-no-time">
          {whyNoTime(measured.failure.error)}
        </p>
      ) : null}
      {!fits ? (
        <p role="alert" className="text-xs text-danger">
          {t("This browser cannot make a video of this size. Choose a smaller one.")}
        </p>
      ) : format?.container === null ? (
        <p role="alert" className="text-xs text-danger">
          {t(
            "This browser cannot make {kind} like this. Choose {other}, a smaller size or fewer images a second.",
            {
              kind: KINDS[s.container],
              other: KINDS[s.container === "mp4" ? "webm" : "mp4"],
            },
          )}
        </p>
      ) : null}
      <Button
        variant="primary"
        disabled={working || !fits || format?.container == null || tour.seconds <= 0}
        onClick={() => void start()}
      >
        {t("Export the video")}
      </Button>
    </section>
  );
}
