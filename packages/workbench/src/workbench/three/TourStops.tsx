import type { JsonValue } from "@bidcad/engine-client";
import { Button, cx, Field, IconButton } from "@bidcad/ui-kit";
import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { asObject, num } from "../dialogs/common/json.ts";
import { NumberInput } from "../dialogs/common/NumberInput.tsx";
import { askTour, momentText, stopAt, type Tour, type TourStop } from "./tourData.ts";

/** Times are sent when the person stops typing. */
const TYPED_MS = 500;

type Change = (id: string, params: Record<string, string | number | boolean>) => Promise<JsonValue | null>;

/** A number that is kept when the person stops typing it. */
function Seconds({
  label,
  value,
  min,
  onKeep,
}: {
  label: string;
  value: number;
  min: number;
  onKeep: (v: number) => void;
}) {
  const id = useId();
  const [draft, setDraft] = useState<number | null>(null);
  const keep = useRef(onKeep);
  keep.current = onKeep;
  useEffect(() => {
    if (draft === null) return;
    const timer = setTimeout(() => {
      keep.current(draft);
      setDraft(null);
    }, TYPED_MS);
    return () => clearTimeout(timer);
  }, [draft]);
  return (
    <Field label={label} htmlFor={id}>
      <NumberInput id={id} min={min} max={3600} value={draft ?? value} onValueChange={setDraft} />
    </Field>
  );
}

/**
 * The stops in order. A click (or Enter) goes there; the chosen one shows its times. With the focus on a
 * stop, Alt and the up or down arrow reorder it and Delete takes it away.
 */
export function TourStops({
  tour,
  on,
  busy,
  onChange,
}: {
  tour: Tour;
  on: boolean;
  busy: boolean;
  onChange: Change;
}) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const [chosen, setChosen] = useState<number | null>(null);
  const passing = useStore(session.camera, (s) => {
    const at = s.camera?.tourTime ?? null;
    return at === null ? null : stopAt(tour, at);
  });
  const list = useRef<HTMLOListElement>(null);
  const last = tour.stops.length;
  const current = chosen !== null && chosen <= last ? chosen : null;
  const focus = (stop: number) => list.current?.querySelector<HTMLElement>(`[data-stop="${stop}"]`)?.focus();

  const go = (s: TourStop) => {
    setChosen(s.stop === current ? null : s.stop);
    if (on) void askTour(session, { action: "seek", tour: tour.handle, time: s.arrival });
  };
  const move = async (stop: number, to: number) => {
    if (to < 1 || to > last || busy) return;
    if ((await onChange("model3d.tour.movestop", { tour: tour.handle, stop, to })) === null) return;
    if (current !== null) setChosen(to);
    requestAnimationFrame(() => focus(to));
  };
  const remove = async (stop: number) => {
    if (busy || (await onChange("model3d.tour.deletestop", { tour: tour.handle, stop })) === null) return;
    setChosen(null);
    requestAnimationFrame(() => focus(Math.min(stop, last - 1)));
  };
  const add = async () => {
    const at = current === null ? {} : { after: current };
    const made = await onChange("model3d.tour.addstop", { tour: tour.handle, ...at });
    if (made === null) return;
    const stop = num(asObject(made).stop, last + 1);
    setChosen(current === null ? null : stop);
    requestAnimationFrame(() =>
      list.current?.querySelector(`[data-stop="${stop}"]`)?.scrollIntoView({ block: "nearest" }),
    );
  };
  const handleKey = (event: KeyboardEvent<HTMLButtonElement>, s: TourStop) => {
    const step = event.key === "ArrowUp" ? -1 : event.key === "ArrowDown" ? 1 : 0;
    if (step !== 0) {
      event.preventDefault();
      if (event.altKey) void move(s.stop, s.stop + step);
      else focus(s.stop + step);
    } else if (event.key === "Delete") {
      event.preventDefault();
      void remove(s.stop);
    }
  };

  return (
    <section aria-label={t("Stops")} className="flex flex-col gap-1">
      <h3 className="text-xs font-semibold text-text-dim">{t("Stops ({n})", { n: last })}</h3>
      <ol ref={list} aria-label={t("Stops")} className="flex max-h-72 flex-col gap-0.5 overflow-auto">
        {tour.stops.map((s) => {
          const open = s.stop === current;
          return (
            <li key={s.stop} className={cx("rounded-bc", open && "border border-panel-border bg-chrome-alt")}>
              <button
                type="button"
                data-stop={s.stop}
                aria-expanded={open}
                aria-current={passing === s.stop ? "step" : undefined}
                onClick={() => go(s)}
                onKeyDown={(e) => handleKey(e, s)}
                className={cx(
                  "flex min-h-(--bc-control-height) w-full cursor-default items-center gap-2 rounded-bc px-2 text-start text-ui",
                  "outline-none hover:bg-control-hover focus-visible:outline-2 focus-visible:outline-focus-ring",
                  passing === s.stop && "text-accent",
                )}
              >
                <span className="flex-1">{t("Stop {n}", { n: s.stop })}</span>
                {s.pause > 0 ? (
                  <span className="text-xs text-text-dim">
                    {t("waits {n} s", { n: new Intl.NumberFormat(locale).format(s.pause) })}
                  </span>
                ) : null}
                <span className="text-xs text-text-dim tabular-nums">{momentText(s.arrival, locale)}</span>
              </button>
              {open ? (
                <div className="flex flex-col gap-1 p-2 pt-0">
                  {s.stop < last || tour.closed ? (
                    <Seconds
                      label={t("Seconds to the next")}
                      value={s.seconds}
                      min={0.1}
                      onKeep={(seconds) =>
                        void onChange("model3d.tour.editstop", { tour: tour.handle, stop: s.stop, seconds })
                      }
                    />
                  ) : null}
                  <Seconds
                    label={t("Wait here (seconds)")}
                    value={s.pause}
                    min={0}
                    onKeep={(pause) =>
                      void onChange("model3d.tour.editstop", { tour: tour.handle, stop: s.stop, pause })
                    }
                  />
                  <div className="flex flex-wrap items-center gap-1">
                    <Button
                      disabled={!on || busy}
                      onClick={() =>
                        void onChange("model3d.tour.editstop", {
                          tour: tour.handle,
                          stop: s.stop,
                          view: true,
                        })
                      }
                    >
                      {t("Use the view as it is now")}
                    </Button>
                    <IconButton
                      icon="chevron-up"
                      label={t("Earlier")}
                      disabled={s.stop === 1 || busy}
                      onClick={() => void move(s.stop, s.stop - 1)}
                    />
                    <IconButton
                      icon="chevron-down"
                      label={t("Later")}
                      disabled={s.stop === last || busy}
                      onClick={() => void move(s.stop, s.stop + 1)}
                    />
                    <IconButton
                      icon="erase"
                      label={t("Delete stop {n}", { n: s.stop })}
                      disabled={last < 2 || busy}
                      onClick={() => void remove(s.stop)}
                    />
                  </div>
                </div>
              ) : null}
            </li>
          );
        })}
      </ol>
      <Button disabled={!on || busy} onClick={() => void add()}>
        {current === null
          ? t("Add the view as the next stop")
          : t("Add the view after stop {n}", { n: current })}
      </Button>
    </section>
  );
}
