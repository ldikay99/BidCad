import { type MouseEvent, type PointerEvent, type RefObject, useState } from "react";
import { useEngineSession } from "../../../engine/index.ts";
import { type Animation, type Track, trackChange } from "./animation.ts";
import { type TimelineControl, timelineOf } from "./control.ts";
import {
  cameraMark,
  type Draft,
  duplicate,
  type MarkId,
  move,
  placeOfShot,
  reorder,
  spanOf,
  stretch,
  timeOfMark,
  trackMark,
} from "./edit.ts";
import { type DragStep, trackDrag } from "./pointer.ts";
import { timelinePrefsOf } from "./prefs.ts";
import { snap, timeOf, toFrame } from "./scale.ts";

/** The column of the names, CSS pixels. */
export const NAMES = 124;
/** Dragging this near an edge goes on scrolling, by this much a frame. */
const EDGE = 28;
const EDGE_STEP = 14;

export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** A key on a row with the value the row has there anyway; it is what is chosen then. */
export async function addTo(control: TimelineControl, row: Track, time: number): Promise<void> {
  const near = 0.5 / control.fps;
  const value = await control.valueAt(row.channel, time);
  const kept = row.keys.filter((k) => Math.abs(k.time - time) > near);
  await control.change([trackChange(row.channel, [...kept, { time, value, ease: null }])], (a) => {
    const keys = a.tracks.find((x) => x.channel === row.channel)?.keys ?? [];
    const i = keys.findIndex((k) => Math.abs(k.time - time) < near);
    return new Set(i < 0 ? [] : [trackMark(row.channel, i)]);
  });
}

/**
 * What presses, drags and double clicks on the rows do. All end here, and are told apart by what is under
 * them: a key, a shot, the ruler, an end of the repeated part or of the chosen keys, or nothing.
 */
export function usePresses({
  box,
  animation,
  rows,
  fps,
  perSecond,
}: {
  box: RefObject<HTMLDivElement | null>;
  animation: Animation;
  rows: readonly Track[];
  fps: number;
  perSecond: number;
}) {
  const session = useEngineSession();
  const control = timelineOf(session);
  const prefs = timelinePrefsOf(session);
  /** The window that chooses, while it is drawn. */
  const [frame, setFrame] = useState<Box | null>(null);
  /** The moment a drag stopped at by itself. */
  const [snapped, setSnapped] = useState<number | null>(null);
  /** The shot that is carried to another place. */
  const [carried, setCarried] = useState<{ shot: number; dx: number; place: number } | null>(null);

  /** Where a point of the window is, in the content. */
  const inside = (p: { x: number; y: number }) => {
    const el = box.current;
    const r = el?.getBoundingClientRect();
    return {
      x: p.x - (r?.left ?? 0) - NAMES + (el?.scrollLeft ?? 0),
      y: p.y - (r?.top ?? 0) + (el?.scrollTop ?? 0),
    };
  };
  const scrollAt = (step: DragStep) => {
    const el = box.current;
    if (el === null) return;
    const r = el.getBoundingClientRect();
    if (step.x > r.right - EDGE) el.scrollLeft += EDGE_STEP;
    else if (step.x < r.left + NAMES + EDGE) el.scrollLeft -= EDGE_STEP;
  };
  const others = (without: ReadonlySet<MarkId>): number[] => [
    0,
    control.store.getState().time,
    ...animation.keys.filter((k) => !without.has(cameraMark(k.key))).map((k) => k.time),
    ...animation.tracks.flatMap((x) =>
      x.keys.filter((_, i) => !without.has(trackMark(x.channel, i))).map((k) => k.time),
    ),
  ];
  const snapTo = (time: number, step: DragStep, without: ReadonlySet<MarkId>) => {
    const to = snap(time, {
      marks: others(without),
      perSecond,
      fps,
      off: prefs.getState().snap === step.ctrl,
    });
    setSnapped(to.on);
    return to.time;
  };
  const rippling = (step: DragStep) => prefs.getState().ripple !== step.shift;

  /** What stays chosen: the engine says which camera keys it touched, the others are known by their moments. */
  const following =
    (moved: ReadonlySet<MarkId>, at: Draft["place"]) =>
    (a: Animation, touched: readonly number[]): ReadonlySet<MarkId> => {
      const out = new Set<MarkId>(touched.map(cameraMark));
      for (const { channel, keys } of a.tracks) {
        const old = animation.tracks.find((x) => x.channel === channel)?.keys ?? [];
        const times = old.flatMap((k, i) => {
          const m = trackMark(channel, i);
          return moved.has(m) ? [at(m, k.time)] : [];
        });
        for (const [i, k] of keys.entries()) {
          if (times.some((v) => Math.abs(v - k.time) < 0.5 / fps)) out.add(trackMark(channel, i));
        }
      }
      return out;
    };

  const pressMark = (e: PointerEvent, mark: MarkId) => {
    const add = e.shiftKey || e.ctrlKey || e.metaKey;
    const was = control.store.getState().marks;
    const already = was.has(mark);
    if (add && !already) control.toggle(mark);
    else if (!already) control.choose([mark]);
    const chosen = control.store.getState().marks;
    const anchor = timeOfMark(animation, mark) ?? 0;
    const start = inside({ x: e.clientX, y: 0 }).x;
    const span = spanOf(animation, chosen);
    let by = 0;
    let doubling = false;
    let last = "";
    trackDrag(e, {
      always: true,
      move: (step) => {
        scrollAt(step);
        const x = inside(step).x;
        const time = snapTo(anchor + (x - start) / perSecond, step, chosen);
        const next = Math.max(time - anchor, -(span?.from ?? 0));
        const how = `${step.alt} ${rippling(step)} ${next}`;
        // Most movements of the pointer stay in the same image of the video.
        if (how === last) return;
        last = how;
        by = next;
        doubling = step.alt;
        control.preview(
          doubling
            ? { changes: duplicate(animation, chosen, by), place: (_, v) => v }
            : move(animation, chosen, by, rippling(step)),
        );
      },
      end: (_, how) => {
        setSnapped(null);
        if (how.moved) {
          const at = control.store.getState().draft?.place;
          const keep = !how.cancelled && Math.abs(by) > 1e-9;
          void control.settle(keep, doubling || at === undefined ? undefined : following(chosen, at));
          return;
        }
        if (how.cancelled) return;
        if (add && already) control.toggle(mark);
        else if (!add) {
          control.choose([mark]);
          void control.seek(anchor);
        }
      },
    });
  };

  const pressStretch = (e: PointerEvent, end: "from" | "to") => {
    const chosen = control.store.getState().marks;
    const span = spanOf(animation, chosen);
    if (span === null || span.to - span.from < 1e-6) return;
    const [fixed, anchor] = end === "to" ? [span.from, span.to] : [span.to, span.from];
    const start = inside({ x: e.clientX, y: 0 }).x;
    trackDrag(e, {
      always: true,
      move: (step) => {
        scrollAt(step);
        const time = snapTo(anchor + (inside(step).x - start) / perSecond, step, chosen);
        const least = 1 / fps / (span.to - span.from);
        const factor = Math.max(least, (time - fixed) / (anchor - fixed));
        control.preview(stretch(animation, chosen, fixed, factor, end === "to" && rippling(step)));
      },
      end: (_, how) => {
        setSnapped(null);
        const at = control.store.getState().draft?.place;
        if (how.moved) void control.settle(!how.cancelled, at && following(chosen, at));
      },
    });
  };

  const pressShot = (e: PointerEvent, shot: number) => {
    const s = animation.shots.find((x) => x.shot === shot);
    if (s === undefined) return;
    const keys = animation.keys.filter((k) => k.key >= s.first && k.key <= s.last);
    const add = e.shiftKey || e.ctrlKey || e.metaKey;
    const own = keys.map((k) => cameraMark(k.key));
    control.choose(add ? [...control.store.getState().marks, ...own] : own);
    const start = inside({ x: e.clientX, y: 0 }).x;
    let to = animation.shots.indexOf(s);
    const from = to;
    trackDrag(e, {
      always: animation.shots.length > 1,
      move: (step) => {
        if (animation.shots.length < 2) return;
        scrollAt(step);
        const dx = inside(step).x - start;
        const next = placeOfShot(animation.shots, shot, (s.from + s.to) / 2 + dx / perSecond);
        if (next !== to) {
          to = next;
          control.preview({ changes: reorder(animation, shot, to), place: (_, v) => v });
        }
        setCarried({ shot, dx, place: to });
      },
      end: (_, how) => {
        setCarried(null);
        if (!how.moved) {
          if (!how.cancelled) void control.seek(s.from);
          return;
        }
        void control.settle(!how.cancelled && to !== from);
      },
    });
  };

  const pressRuler = (e: PointerEvent) => {
    const go = (step: { x: number; ctrl?: boolean }) => {
      const free = timeOf(inside({ x: step.x, y: 0 }).x, perSecond);
      void control.seek(toFrame(free, fps));
    };
    go({ x: e.clientX });
    trackDrag(e, {
      always: true,
      move: (step) => {
        scrollAt(step);
        go(step);
      },
      end: () => undefined,
    });
  };

  const pressPart = (e: PointerEvent, end: "from" | "to") => {
    trackDrag(e, {
      move: (step) => {
        const { part } = control.store.getState();
        if (part === null) return;
        const time = Math.min(animation.seconds, snapTo(timeOf(inside(step).x, perSecond), step, new Set()));
        const next =
          end === "from"
            ? { ...part, from: Math.min(time, part.to) }
            : { ...part, to: Math.max(time, part.from) };
        control.store.setState({ part: next });
      },
      end: () => {
        setSnapped(null);
        control.setPlay({});
      },
    });
  };

  /** On nothing: a click goes there, a drag chooses what it encloses. */
  const pressNothing = (e: PointerEvent) => {
    const add = e.shiftKey || e.ctrlKey || e.metaKey;
    const from = inside({ x: e.clientX, y: e.clientY });
    const was = control.store.getState().marks;
    // A finger scrolls.
    const touch = e.pointerType === "touch";
    trackDrag(e, {
      always: !touch,
      move: (step) => {
        if (touch) return;
        scrollAt(step);
        const to = inside(step);
        const next = {
          x: Math.max(0, Math.min(from.x, to.x)),
          y: Math.min(from.y, to.y),
          width: Math.abs(to.x - from.x),
          height: Math.abs(to.y - from.y),
        };
        setFrame(next);
        const [a, b] = [timeOf(next.x, perSecond), timeOf(next.x + next.width, perSecond)];
        const found: MarkId[] = add ? [...was] : [];
        const el = box.current;
        const top = (el?.getBoundingClientRect().top ?? 0) - (el?.scrollTop ?? 0);
        for (const lane of el?.querySelectorAll<HTMLElement>("[data-lane]") ?? []) {
          const r = lane.getBoundingClientRect();
          if (r.bottom - top < next.y || r.top - top > next.y + next.height) continue;
          const row = lane.dataset.lane;
          if (row === "camera") {
            for (const k of animation.keys) if (k.time >= a && k.time <= b) found.push(cameraMark(k.key));
          } else {
            for (const [i, k] of (animation.tracks.find((x) => x.channel === row)?.keys ?? []).entries())
              if (k.time >= a && k.time <= b) found.push(trackMark(row ?? "", i));
          }
        }
        control.choose(found);
      },
      end: (_, how) => {
        setFrame(null);
        if (how.moved) {
          if (how.cancelled) control.choose(was);
          return;
        }
        if (how.cancelled || add) return;
        control.choose([]);
        void control.seek(toFrame(timeOf(from.x, perSecond), fps));
      },
    });
  };

  const down = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || !(e.target instanceof Element)) return;
    const at = <K extends string>(name: K) => (e.target as Element).closest<HTMLElement>(`[data-${name}]`);
    if (at("names")) return;
    const mark = at("mark");
    const part = at("part");
    // The keys go on from here; without the browser's own drag or text selection, and without the menu of the
    // drawing, which the workbench opens for a finger that rests: it would take the keyboard away.
    if (mark !== null || e.pointerType !== "mouse") {
      e.target.closest<HTMLElement>("button, [tabindex]")?.focus({ preventScroll: true });
      e.preventDefault();
    }
    if (mark?.dataset.mark) pressMark(e, mark.dataset.mark);
    else if (part) pressPart(e, part.dataset.part === "from" ? "from" : "to");
    else if (at("ruler")) pressRuler(e);
    else if (at("stretch")) pressStretch(e, at("stretch")?.dataset.stretch === "from" ? "from" : "to");
    else if (at("shot")) pressShot(e, Number(at("shot")?.dataset.shot));
    else pressNothing(e);
  };

  const double = (e: MouseEvent) => {
    if (!(e.target instanceof Element) || e.target.closest("[data-mark], [data-names], [data-ruler]")) return;
    const row = e.target.closest<HTMLElement>("[data-lane]")?.dataset.lane;
    if (row === undefined || prefs.getState().show === "curves") return;
    const time = toFrame(timeOf(inside({ x: e.clientX, y: 0 }).x, perSecond), fps);
    if (row === "camera") void control.change([{ do: "add", time }]);
    else void addTo(control, rows.find((x) => x.channel === row) ?? { channel: row, keys: [] }, time);
  };
  const over = (e: PointerEvent) => {
    const mark =
      e.target instanceof Element ? e.target.closest<HTMLElement>("[data-mark^=c]")?.dataset.mark : undefined;
    const key = mark?.includes(":") ? Number.NaN : Number(mark?.slice(1));
    control.hover(Number.isFinite(key) ? key : null);
  };

  return { down, double, over, snapped, frame, carried };
}
