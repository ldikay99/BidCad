import type { JsonValue } from "@bidcad/engine-client";
import type { Room3d } from "@bidcad/protocol";
import { Button, cx, Icon, Popover, Select } from "@bidcad/ui-kit";
import { useEffect, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { timelineOf } from "./control.ts";
import { filmWords } from "./names.ts";
import { Quantity } from "./Quantity.tsx";
import { Searching } from "./Searching.tsx";
import { SHOT_KINDS, ShotDrawing, type ShotKind } from "./ShotDrawing.tsx";

const VIEW = "view";
const BUILDING = "building";
const CHOSEN = "chosen";

/** The button that offers the ready-made shots. */
export function AddShot({ label, primary = false }: { label?: string; primary?: boolean }) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const text = label ?? t("Add a shot");
  return (
    <Popover
      title={t("Add a shot")}
      closeLabel={t("Close")}
      side="top"
      align="start"
      open={open}
      onOpenChange={setOpen}
      className="max-h-[min(70dvh,30rem)] w-[min(23rem,calc(100vw-1rem))] overflow-auto"
      trigger={
        <Button variant={primary ? "primary" : "default"} className="px-2!">
          <Icon name="film" size={16} />
          <span className="hidden @min-[34rem]:inline">{text}</span>
          <span className="sr-only @min-[34rem]:hidden">{text}</span>
        </Button>
      }
    >
      <Shots close={() => setOpen(false)} />
    </Popover>
  );
}

function Shots({ close }: { close: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const control = timelineOf(session);
  const selected = useEngineState((s) => s.selection[0] ?? null);
  const busy = useStore(control.store, (s) => s.busy);
  const error = useStore(control.store, (s) => s.error);
  const [rooms, setRooms] = useState<readonly Room3d[]>([]);
  const [around, setAround] = useState(selected === null ? VIEW : CHOSEN);
  const [seconds, setSeconds] = useState(5);
  useEffect(() => {
    let live = true;
    session.engine
      ?.ext("view3d.rooms")
      .then((r) => live && setRooms(r.value.rooms))
      // Without the list there is still what the view shows.
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [session]);
  const names: Readonly<Record<ShotKind, string>> = {
    reveal: t("Reveal"),
    halfOrbit: t("Half a turn"),
    slide: t("Slide by"),
    pushIn: t("Come closer"),
    pullOut: t("Go back"),
    rise: t("Rise"),
    crane: t("Crane"),
    follow: t("Walk through"),
    still: t("Still"),
  };
  const add = async (kind: ShotKind) => {
    const params: Record<string, JsonValue> = { kind, seconds, outside: t("Outside") };
    if (control.handle !== null) params.tour = control.handle;
    if (around === CHOSEN && selected !== null) params.object = selected;
    else if (around === VIEW || around === BUILDING) params.of = around;
    else params.room = around;
    if (await control.begin("model3d.tour.shot", params)) close();
  };
  const film = async () => {
    if (await control.begin("model3d.tour.film", filmWords(t))) close();
  };
  return (
    <div className="flex flex-col gap-2 p-2">
      <div className="flex items-center gap-3">
        <Select
          aria-label={t("What it shows")}
          value={around}
          onValueChange={setAround}
          options={[
            { value: VIEW, label: t("What the view shows") },
            { value: BUILDING, label: t("The whole model") },
            ...(selected === null ? [] : [{ value: CHOSEN, label: t("The selected object") }]),
            ...rooms.map((r, i) => ({
              value: r.handle,
              label: r.name === "" ? t("Room {n}", { n: i + 1 }) : r.name,
            })),
          ]}
          className="min-w-0 flex-1"
        />
        <Quantity
          label={t("Lasts")}
          unit="s"
          value={seconds}
          step={1}
          min={0.5}
          max={600}
          onKeep={setSeconds}
        />
      </div>
      <ul className="grid grid-cols-3 gap-1">
        {SHOT_KINDS.map((kind) => (
          <li key={kind}>
            <button
              type="button"
              disabled={busy}
              onClick={() => void add(kind)}
              className={cx(
                "flex w-full cursor-default flex-col items-center gap-1 rounded-bc border border-panel-border bg-panel p-1.5 text-ui",
                "hover:border-accent hover:bg-control-hover disabled:pointer-events-none disabled:opacity-50",
              )}
            >
              <ShotDrawing kind={kind} />
              {names[kind]}
            </button>
          </li>
        ))}
      </ul>
      <Searching any className="justify-center" />
      {error === null ? null : (
        <p role="alert" className="text-xs text-danger">
          {error}
        </p>
      )}
      <Button disabled={busy} onClick={() => void film()}>
        <Icon name="film" size={16} />
        {t("Make a film of the model")}
      </Button>
    </div>
  );
}
