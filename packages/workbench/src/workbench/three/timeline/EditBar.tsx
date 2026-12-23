import { Button, cx, Icon, IconButton, Popover } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { TourVideo } from "../TourVideo.tsx";
import type { Tour } from "../tourData.ts";
import { isRunning, tourVideosOf } from "../tourVideos.ts";
import { AddShot } from "./AddShot.tsx";
import { timelineOf } from "./control.ts";
import { timelinePrefsOf } from "./prefs.ts";
import { Searching } from "./Searching.tsx";

const SWITCH = "aria-pressed:bg-control aria-pressed:text-accent";

/** What is added to the animation, what the rows show, and how dragging behaves. */
export function EditBar({
  tour,
  zoom,
}: {
  tour: Tour | null;
  zoom: { by: (f: number) => void; fit: () => void };
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const control = timelineOf(session);
  const prefs = timelinePrefsOf(session);
  const { snap, ripple, show } = useStore(prefs);
  const busy = useStore(control.store, (s) => s.busy);
  // What it says needs their room, and they do nothing until it is over.
  const filming = useEngineState((s) => s.loading?.stage === "filming");
  // The words change with the place of the playhead, not with every moment.
  const place = useStore(control.store, () => control.place().kind);
  const words = {
    new: t("Add a key"),
    next: t("Add the next key"),
    take: t("Take this view"),
  }[place];
  return (
    <div
      role="toolbar"
      aria-label={t("Edit the animation")}
      className="flex min-h-8 shrink-0 items-center gap-1.5 px-1.5 py-1"
    >
      <Button variant="primary" disabled={busy} aria-keyshortcuts="K" onClick={() => void control.addKey()}>
        <Icon name="key-add" size={16} />
        {words}
      </Button>
      <AddShot />
      <fieldset
        aria-label={t("Rows")}
        className="m-0 ms-1.5 flex min-w-0 shrink-0 rounded-bc border border-field-border p-0"
      >
        {(["keys", "curves"] as const).map((v) => (
          <button
            key={v}
            type="button"
            aria-pressed={show === v}
            onClick={() => prefs.setState({ show: v })}
            className={cx(
              "h-[calc(var(--bc-control-height)-2px)] cursor-default px-2.5 text-ui text-text-dim first:rounded-s-bc last:rounded-e-bc",
              "hover:bg-control-hover aria-pressed:bg-control-active aria-pressed:text-text",
            )}
          >
            {v === "keys" ? t("Keys") : t("Curves")}
          </button>
        ))}
      </fieldset>
      <span className="flex min-w-0 flex-1 px-1.5">
        <Searching />
      </span>
      <IconButton
        icon="ripple"
        label={
          ripple
            ? t("Later keys go along when you move one (Shift: not now)")
            : t("Only the key you move changes (Shift: later ones go along)")
        }
        aria-pressed={ripple}
        onClick={() => prefs.setState({ ripple: !ripple })}
        className={SWITCH}
      />
      <IconButton
        icon="magnet"
        label={
          snap
            ? t("Dragging jumps to seconds and keys (Ctrl: not now)")
            : t("Dragging is free (Ctrl: jump to seconds and keys)")
        }
        aria-pressed={snap}
        onClick={() => prefs.setState({ snap: !snap })}
        className={SWITCH}
      />
      <span className={cx("hidden items-center", !filming && "@min-[34rem]:flex")}>
        <IconButton icon="zoom-out" label={t("Less detail (-)")} onClick={() => zoom.by(1 / 1.5)} />
        <IconButton icon="zoom-extents" label={t("See it all (F)")} onClick={zoom.fit} />
        <IconButton icon="zoom-in" label={t("More detail (+)")} onClick={() => zoom.by(1.5)} />
      </span>
      <VideoButton tour={tour} />
    </div>
  );
}

function VideoButton({ tour }: { tour: Tour | null }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const done = useStore(tourVideosOf(session).store, (s) => {
    const v = s.videos.find(isRunning);
    if (v === undefined) return null;
    return v.progress && v.progress.frames > 0 ? Math.floor((v.progress.done / v.progress.frames) * 100) : 0;
  });
  return (
    <Popover
      title={t("Make a video")}
      closeLabel={t("Close")}
      side="top"
      align="end"
      className="max-h-[min(76dvh,38rem)] w-[min(21rem,calc(100vw-1rem))] overflow-auto"
      trigger={
        <Button disabled={tour === null} className="px-2.5!">
          <Icon name="export" size={16} />
          <span className="tabular-nums">{done === null ? t("Video") : t("Video, {n} %", { n: done })}</span>
        </Button>
      }
    >
      <div className="flex flex-col gap-3 p-2">
        <TourVideo tour={tour} />
      </div>
    </Popover>
  );
}
