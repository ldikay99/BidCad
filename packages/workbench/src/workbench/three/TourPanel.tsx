import { Button, Checkbox, Field, Icon, IconButton, Input, Select } from "@bidcad/ui-kit";
import { type KeyboardEvent, useEffect, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useUi } from "../../state/ui.ts";
import { asObject, str } from "../dialogs/common/json.ts";
import { is3d } from "./actions.ts";
import { Panel3d } from "./PanelFrame3d.tsx";
import { TourFindings } from "./TourFindings.tsx";
import { TourPlayer } from "./TourPlayer.tsx";
import { TourStops } from "./TourStops.tsx";
import { TourVideo } from "./TourVideo.tsx";
import { timelinePrefsOf } from "./timeline/prefs.ts";
import { askTour, momentText, type Tour, tourShown, useAction, useTours } from "./tourData.ts";
import { tourPrefsOf } from "./tourPrefs.ts";

/** The tour's name: Enter or leaving the field keeps it, Escape gives it up. */
function TourName({ tour, onRename }: { tour: Tour; onRename: (name: string) => void }) {
  const { t } = useI18n();
  const [draft, setDraft] = useState<string | null>(null);
  const keep = () => {
    const name = draft?.trim() ?? "";
    if (name !== "" && name !== tour.name) onRename(name);
    setDraft(null);
  };
  const handleKey = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key !== "Enter" && event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Enter") keep();
    else setDraft(null);
  };
  return (
    <Input
      aria-label={t("Name of the tour")}
      value={draft ?? tour.name}
      maxLength={120}
      onChange={(e) => setDraft(e.target.value)}
      onKeyDown={handleKey}
      onBlur={keep}
    />
  );
}

/** Tours of the building: made, changed, played and filmed. */
export default function TourPanel() {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const prefs = tourPrefsOf(session);
  const on = useEngineState(is3d);
  const recording = useEngineState((s) => s.view3d?.recording ?? false);
  const playing = useEngineState((s) => s.view3d?.tour?.playing ?? false);
  const shown = useEngineState((s) => s.view3d?.tour?.handle ?? null);
  const { tours, error: unread } = useTours();
  const { run, busy, error } = useAction();
  const chosen = useStore(prefs, (s) => s.tour);
  const small = useUi((s) => s.smallPanels.includes("tours"));
  const setPanelSmall = useUi((s) => s.setPanelSmall);
  const [film, setFilm] = useState(false);
  /** Counts the person's changes: the way is looked over again after each. */
  const [changes, setChanges] = useState(0);
  const tour = tours === null ? null : tourShown(tours, chosen ?? shown);
  const handle = tour?.handle ?? null;

  // The way of the chosen tour is drawn over the model as long as the palette is open.
  useEffect(() => {
    if (!on || handle === null || shown === handle) return;
    void askTour(session, { action: "show", tour: handle });
  }, [session, on, handle, shown]);
  useEffect(
    () => () => {
      const view = session.store.getState().view3d;
      const used = timelinePrefsOf(session).getState().open;
      if (view?.tour && !view.tour.playing && !used) void askTour(session, { action: "close" });
    },
    [session],
  );

  const pick = (h: string | null) => prefs.setState({ tour: h });
  const change = async (id: string, params: Record<string, string | number | boolean>) => {
    // The palette looks the way over itself, once the person stops.
    const made = await run(id, id.startsWith("model3d.tour.") ? { ...params, check: false } : params);
    if (made !== null) setChanges((n) => n + 1);
    return made;
  };
  const make = async (id: string) => {
    const made = await run(id, {});
    if (made === null) return;
    pick(str(asObject(made).handle) || null);
    setChanges((n) => n + 1);
  };
  const record = async () => {
    if (!recording) {
      await askTour(session, { action: "record" });
      return;
    }
    const status = await askTour(session, { action: "keep" });
    if (status === null) return;
    const made = await run("model3d.tour.record", { metres: true, samples: status.samples, check: false });
    if (made === null) return;
    pick(str(asObject(made).handle) || null);
    setChanges((n) => n + 1);
  };

  const title = t("Camera Tours");
  if (tours === null) {
    return (
      <Panel3d title={title} wide>
        <p role={unread === null ? "status" : "alert"} className="p-3 text-text-dim">
          {unread ?? t("Loading…")}
        </p>
      </Panel3d>
    );
  }
  const shrink = (
    <IconButton
      icon={small ? "chevron-down" : "chevron-up"}
      label={small ? t("Show the whole palette") : t("Make small to see the view")}
      aria-expanded={!small}
      onClick={() => setPanelSmall("tours", !small)}
    />
  );
  const recorder = (
    <Button disabled={!on || busy} onClick={() => void record()}>
      {recording ? t("Stop and keep the walk") : t("Record a walk")}
    </Button>
  );
  const player = tour === null || !on ? null : <TourPlayer tour={tour} />;
  const note = recording ? (
    <p role="status" className="text-xs text-text-dim">
      {t("Recording. Walk or turn the view: everything it shows is remembered.")}
    </p>
  ) : null;
  const problem =
    error === null ? null : (
      <p role="alert" className="text-xs text-danger">
        {error}
      </p>
    );

  if (small) {
    return (
      <Panel3d title={title} wide collapsed actions={shrink}>
        <div className="flex flex-col gap-2 p-2">
          {player}
          <div className="flex flex-wrap items-center gap-2">{recorder}</div>
          {note}
          {problem}
        </div>
      </Panel3d>
    );
  }
  return (
    <Panel3d title={title} wide tall actions={shrink}>
      <div className="flex flex-col gap-3 p-3">
        <fieldset className="m-0 flex min-w-0 flex-col gap-1 border-0 p-0" disabled={busy}>
          <legend className="mb-1 text-xs font-semibold text-text-dim">{t("Make a tour")}</legend>
          <div className="grid grid-cols-2 gap-1">
            <Button onClick={() => void make("model3d.tour.rooms")}>{t("Through the rooms")}</Button>
            <Button onClick={() => void make("model3d.tour.orbit")}>{t("Around the building")}</Button>
            <Button onClick={() => void make("model3d.tour.cameras")}>{t("From the cameras")}</Button>
            <Button disabled={!on} onClick={() => void make("model3d.tour.new")}>
              {t("From this view")}
            </Button>
          </div>
          <div className="flex">{recorder}</div>
          {busy ? (
            <p role="status" className="text-xs text-text-dim">
              {t("Working…")}
            </p>
          ) : null}
          {note}
          {on ? null : (
            <p className="text-xs text-text-dim">{t("Turn on the 3D view to play and record tours.")}</p>
          )}
          {problem}
        </fieldset>
        {tour === null ? (
          <p className="text-text-dim">
            {t("There are no tours yet. Make one with a click, or add views one by one.")}
          </p>
        ) : (
          <>
            <Field label={t("Tour")}>
              <Select
                aria-label={t("Tour")}
                value={tour.handle}
                onValueChange={pick}
                options={tours.map((x) => ({
                  value: x.handle,
                  label: t("{name} ({time})", { name: x.name, time: momentText(x.seconds, locale) }),
                }))}
                className="w-full"
              />
            </Field>
            <div className="flex items-center gap-1">
              <TourName
                key={tour.handle}
                tour={tour}
                onRename={(name) => void run("model3d.tour.edit", { tour: tour.handle, name, check: false })}
              />
              <IconButton
                icon="erase"
                label={t("Delete the tour {name}", { name: tour.name })}
                disabled={busy}
                onClick={() => {
                  pick(null);
                  void run("model3d.tour.delete", { tour: tour.handle });
                }}
              />
            </div>
            {player}
            <Button
              disabled={!on}
              onClick={() => {
                timelinePrefsOf(session).setState({ open: true, slim: false });
                session.three.setState({ panel: null });
              }}
            >
              <Icon name="timeline" size={16} />
              {t("Edit it on the timeline")}
            </Button>
            <TourFindings
              key={`findings ${tour.handle}`}
              tour={tour}
              changes={changes}
              wait={playing}
              onFix={change}
            />
            <TourStops key={`stops ${tour.handle}`} tour={tour} on={on} busy={busy} onChange={change} />
            <Checkbox
              checked={tour.closed}
              onCheckedChange={(v) =>
                void change("model3d.tour.edit", { tour: tour.handle, closed: v === true })
              }
            >
              {t("Return to the first stop at the end")}
            </Checkbox>
            <Button aria-expanded={film} onClick={() => setFilm((v) => !v)}>
              {t("Make a video")}
            </Button>
          </>
        )}
        <TourVideo tour={film ? tour : null} />
      </div>
    </Panel3d>
  );
}
