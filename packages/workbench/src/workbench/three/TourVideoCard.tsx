import { Button } from "@bidcad/ui-kit";
import { useEffect, useRef, useState } from "react";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { fileSizeText } from "./fileTypes.ts";
import { videoFormat } from "./tourFormat.ts";
import { chooseVideoFile, longTime, type TourVideo, tourVideosOf, videoFileName } from "./tourVideos.ts";

function Preview({ image }: { image: ImageBitmap }) {
  const { t } = useI18n();
  const ref = useRef<HTMLCanvasElement>(null);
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
      aria-label={t("The image being made")}
      className="max-h-48 w-full object-contain"
    />
  );
}

/** The finished video, to look at before it is kept. */
function Watch({ url, name }: { url: string; name: string }) {
  const { t } = useI18n();
  const ref = useRef<HTMLVideoElement>(null);
  const [playing, setPlaying] = useState(false);
  // A host page may not let the page play what it made; the file is as good.
  const [barred, setBarred] = useState(false);
  const toggle = () => {
    const v = ref.current;
    if (v === null) return;
    if (v.paused) void v.play().catch(() => setPlaying(false));
    else v.pause();
  };
  if (barred) return null;
  return (
    <div className="flex flex-col items-start gap-1">
      <video
        ref={ref}
        src={url}
        aria-label={name}
        muted
        playsInline
        preload="auto"
        onPlay={() => setPlaying(true)}
        onPause={() => setPlaying(false)}
        onEnded={() => setPlaying(false)}
        onError={() => setBarred(true)}
        className="max-h-48 w-full"
      />
      <Button onClick={toggle}>{playing ? t("Pause") : t("Watch it")}</Button>
    </div>
  );
}

/** One video: how long it will take, how far it is, and the file. */
export function TourVideoCard({ video }: { video: TourVideo }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const videos = tourVideosOf(session);
  const { progress, cost, result, status } = video;
  const number = new Intl.NumberFormat(locale);
  const paused = progress?.state === "paused";
  const fraction = progress && progress.frames > 0 ? progress.done / progress.frames : 0;
  const card = useRef<HTMLLIElement>(null);
  useEffect(() => {
    if (status !== "running") card.current?.scrollIntoView({ block: "nearest" });
  }, [status]);

  const start = async () => {
    const { width, height, fps = 30, quality = "good" } = video.options;
    const format = await videoFormat({ width, height, fps, quality });
    const to = await chooseVideoFile(session, video.name, format.container ?? "mp4", t("Video"));
    if (to !== "cancelled") videos.start(video.id, to.file);
  };
  const download = () => {
    if (!result?.url) return;
    const a = document.createElement("a");
    a.href = result.url;
    a.download = videoFileName(video.name, result.container);
    a.click();
  };

  const line = (): string => {
    switch (status) {
      case "measuring":
        return t("Making one image to know how long it takes…");
      case "asking":
        return cost === null
          ? ""
          : t("It will take about {time}: {n} images, {each} s each.", {
              time: longTime(cost.totalMs, locale),
              n: number.format(cost.frames),
              each: new Intl.NumberFormat(locale, { maximumSignificantDigits: 2 }).format(
                cost.frameMs / 1000,
              ),
            });
      case "cancelled":
        return t("Cancelled");
      case "failed":
        return video.error ?? t("Failed");
      case "done":
        return result === null
          ? ""
          : t("{w} × {h}, {n} images, {size}", {
              w: result.width,
              h: result.height,
              n: number.format(result.frames),
              size: fileSizeText(result.bytes, locale),
            });
      case "running": {
        if (progress === null || progress.state === "preparing") return t("Preparing the scene…");
        if (progress.state === "finishing") return t("Finishing…");
        const values = { done: number.format(progress.done), n: number.format(progress.frames) };
        if (paused) return t("Paused at image {done} of {n}", values);
        return progress.remainingMs === null
          ? t("Image {done} of {n}", values)
          : t("Image {done} of {n}, {time} left", {
              ...values,
              time: longTime(progress.remainingMs, locale),
            });
      }
    }
  };
  const made = cost?.device || result?.device || "";

  return (
    <li
      ref={card}
      aria-label={video.name}
      className="flex flex-col gap-1 rounded-bc border border-panel-border p-2"
    >
      <p className="truncate font-semibold">{video.name}</p>
      <p
        role={status === "failed" ? "alert" : status === "running" ? undefined : "status"}
        className={status === "failed" ? "text-xs text-danger" : "text-xs text-text-dim"}
      >
        {line()}
      </p>
      {status === "asking" ? (
        <p className="text-xs text-text-dim">
          {t("You can go on drawing meanwhile, and stop it at any moment.")}
          {made === "" ? null : ` ${t("Made with {name}.", { name: made })}`}
        </p>
      ) : null}
      {status === "running" ? (
        <div
          role="progressbar"
          aria-label={t("Making the video {name}", { name: video.name })}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.floor(fraction * 100)}
          className="h-1.5 overflow-hidden rounded bg-field-border"
        >
          <svg aria-hidden="true" className="block size-full fill-accent">
            <rect width={`${fraction * 100}%`} height="100%" />
          </svg>
        </div>
      ) : null}
      {video.preview === null ? null : <Preview image={video.preview} />}
      {result?.url ? <Watch url={result.url} name={video.name} /> : null}
      {status === "done" && result !== null && result.url === null ? (
        <p className="text-xs text-text-dim">{t("Saved as {name}.", { name: video.file ?? "" })}</p>
      ) : null}
      <div className="flex flex-wrap gap-1">
        {status === "asking" ? (
          <Button variant="primary" onClick={() => void start()}>
            {t("Start")}
          </Button>
        ) : null}
        {status === "running" ? (
          <Button onClick={() => (paused ? videos.resume(video.id) : videos.pause(video.id))}>
            {paused ? t("Resume") : t("Pause")}
          </Button>
        ) : null}
        {status === "running" && progress !== null && progress.done > 0 && progress.state !== "finishing" ? (
          <Button onClick={() => videos.finish(video.id)}>{t("Stop here and keep it")}</Button>
        ) : null}
        {status === "running" || status === "measuring" || status === "asking" ? (
          <Button onClick={() => videos.cancel(video.id)}>
            {status === "asking" ? t("Not now") : t("Cancel")}
          </Button>
        ) : (
          <>
            {result?.url ? (
              <Button variant="primary" onClick={download}>
                {t("Download")}
              </Button>
            ) : null}
            <Button variant="ghost" onClick={() => videos.remove(video.id)}>
              {t("Remove")}
            </Button>
          </>
        )}
      </div>
    </li>
  );
}
