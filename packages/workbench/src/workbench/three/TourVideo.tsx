import type { VideoPicture, VideoQuality } from "@bidcad/engine-client";
import { Button, Field, IconButton, Select } from "@bidcad/ui-kit";
import { useEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { useShallow } from "zustand/react/shallow";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { readCanvasTheme } from "../../state/canvasTheme.ts";
import { fileSizeText } from "./fileTypes.ts";
import {
  canTurn,
  pixels,
  type Quality,
  type Resolution,
  resolutionsFor,
  resolutionValue,
} from "./renderFormats.ts";
import { MAKE_WITH, type MakeWith, renderPrefsOf } from "./renderPrefs.ts";
import { shapeDetail, shapeName, TILES, tileValue } from "./shapeLabels.ts";
import { TourVideoCard } from "./TourVideoCard.tsx";
import type { Tour } from "./tourData.ts";
import { type VideoFormat, videoFormat } from "./tourFormat.ts";
import { FPS, type Fps, SHUTTERS, type Shutter, tourPrefsOf, videoSize } from "./tourPrefs.ts";
import { chooseVideoFile, isRunning, longTime, tourVideosOf } from "./tourVideos.ts";

/** Samples of each pixel of a realistic image. */
const SAMPLES: Readonly<Record<Quality, number>> = { draft: 16, good: 64, best: 256 };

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
  const { size, resolution, fits } = videoSize(s, custom, view);
  const frames = Math.max(1, Math.round(tour.seconds * s.fps));
  const [format, setFormat] = useState<VideoFormat | null>(null);
  const { width, height } = size;
  useEffect(() => {
    let live = true;
    setFormat(null);
    if (!fits) return;
    void videoFormat({ width, height, fps: s.fps, quality: s.quality }).then((f) => live && setFormat(f));
    return () => {
      live = false;
    };
  }, [width, height, fits, s.fps, s.quality]);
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
  const details: Record<Quality, string> = { draft: t("Draft"), good: t("Good"), best: t("Best") };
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
  const start = async () => {
    if (format?.container == null) return;
    const options = {
      tour: tour.handle,
      ...size,
      fps: s.fps,
      quality: s.quality,
      picture: s.picture,
      samples: SAMPLES[s.detail],
      motionBlur: s.shutter,
      device: s.device,
      ...(root.current ? { theme: readCanvasTheme(root.current) } : {}),
    };
    // A realistic one asks for the file once the person knows how long it takes.
    if (s.picture === "realistic") {
      videos.add(tour.name, options);
      return;
    }
    const to = await chooseVideoFile(session, tour.name, format.container, t("Video"));
    if (to !== "cancelled") videos.add(tour.name, { ...options, file: to.file });
  };

  return (
    <section ref={root} aria-label={t("Video of the tour")} className="flex flex-col gap-2">
      <Field label={t("Picture")}>
        <Select
          aria-label={t("Picture")}
          value={s.picture}
          onValueChange={(v) => prefs.setState({ picture: v as VideoPicture })}
          options={[
            { value: "view", label: t("3D view") },
            { value: "realistic", label: t("Realistic") },
          ]}
          className="w-full"
        />
      </Field>
      <p className="text-xs text-text-dim">
        {s.picture === "view"
          ? t("What the 3D view shows, in its present style. Fast.")
          : t("Every image is rendered with real light. Slow: one is made first to know how long all take.")}
      </p>
      {s.picture === "realistic" ? (
        <>
          <Field label={t("Realistic quality")}>
            <Select
              aria-label={t("Realistic quality")}
              value={s.detail}
              onValueChange={(v) => prefs.setState({ detail: v as Quality })}
              options={(Object.keys(SAMPLES) as Quality[]).map((q) => ({ value: q, label: details[q] }))}
              className="w-full"
            />
          </Field>
          <Field label={t("Make with")}>
            <Select
              aria-label={t("Make with")}
              value={s.device}
              onValueChange={(v) => prefs.setState({ device: v as MakeWith })}
              options={MAKE_WITH.map((value) => ({ value, label: devices[value] }))}
              className="w-full"
            />
          </Field>
        </>
      ) : null}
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
      {s.picture === "view" ? (
        <Field label={t("Motion blur")}>
          <Select
            aria-label={t("Motion blur")}
            value={String(s.shutter)}
            onValueChange={(v) => prefs.setState({ shutter: Number(v) as Shutter })}
            options={SHUTTERS.map((v) => ({ value: String(v), label: shutters[v] }))}
            className="w-full"
          />
        </Field>
      ) : null}
      <Field label={t("File quality")}>
        <Select
          aria-label={t("File quality")}
          value={s.quality}
          onValueChange={(v) => prefs.setState({ quality: v as VideoQuality })}
          options={(Object.keys(qualities) as VideoQuality[]).map((q) => ({ value: q, label: qualities[q] }))}
          className="w-full"
        />
      </Field>
      <p role="status" className="text-xs text-text-dim" data-testid="video-summary">
        {t("{w} × {h} pixels, {n} images", { w: width, h: height, n: number.format(frames) })}
        {format?.container
          ? `. ${t("{kind}, up to about {size}", {
              kind: format.name,
              size: fileSizeText((format.bitrate / 8) * tour.seconds, locale),
            })}`
          : null}
        {s.picture === "view" && s.pace !== null
          ? `. ${t("About {time} to make", {
              time: longTime((s.pace * frames * width * height) / 1e6, locale),
            })}`
          : null}
      </p>
      {!fits || format?.container === null ? (
        <p role="alert" className="text-xs text-danger">
          {t("This browser cannot make a video of this size. Choose a smaller one.")}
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
