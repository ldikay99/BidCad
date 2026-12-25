import type { JsonValue, Tour3dParams } from "@bidcad/engine-client";
import { createStore, type StoreApi } from "zustand/vanilla";
import { type EngineSession, wasStopped } from "../../../engine/index.ts";
import { errorText } from "../../dialogs/common/errors.ts";
import { asArray, asObject, num, str } from "../../dialogs/common/json.ts";
import { aheadOf, goAhead } from "../ahead.ts";
import { changesTours } from "../tourData.ts";
import { tourPrefsOf } from "../tourPrefs.ts";
import { type Animation, animationOf, type Change, keyAt, type TrackChannel } from "./animation.ts";
import {
  type Copied,
  cameraKeys,
  cameraMark,
  copy,
  type Draft,
  type MarkId,
  type Marks,
  paste,
  remove,
} from "./edit.ts";
import { Latest } from "./latest.ts";
import { toFrame } from "./scale.ts";

/** Seconds from the last key to one that is added after it. */
export const NEXT_KEY = 3;

export type Repeat = "once" | "all" | "part";

export interface TimelineState {
  /** `undefined` until it is read for the first time; `null`: there is none. */
  animation: Animation | null | undefined;
  error: string | null;
  /** A change is being made. */
  busy: boolean;
  marks: Marks;
  /** Being taken away: out of sight already. */
  gone: Marks;
  /** The mark the arrow keys go on from. */
  current: MarkId | null;
  /** What a drag would make, while it lasts. */
  draft: Draft | null;
  /** The seconds that are in sight when all is: a little longer or shorter keeps the scale, so nothing jumps. */
  fitted: number | null;
  /** The playhead, seconds. */
  time: number;
  repeat: Repeat;
  part: { from: number; to: number } | null;
  speed: number;
  look: "camera" | "free";
  /** The key under the pointer, here or in the 3D view. */
  hover: number | null;
}

const NOTHING: Marks = new Set();

const START: TimelineState = {
  animation: undefined,
  error: null,
  busy: false,
  marks: NOTHING,
  gone: NOTHING,
  current: null,
  draft: null,
  fitted: null,
  time: 0,
  repeat: "once",
  part: null,
  speed: 1,
  look: "camera",
  hover: null,
};

/** The numbers of the camera keys an answer of the engine is about. */
const touchedOf = (answer: JsonValue): number[] =>
  asArray(asObject(answer).selected).filter((n) => typeof n === "number");

/** What is chosen after a change; `touched` are the numbers of the camera keys the engine says it was about. */
type Keep = (a: Animation, touched: readonly number[]) => Marks;

/**
 * The timeline of a session: what is chosen, where the playhead is, and the requests to the engine. It lives
 * beside the session, so closing the timeline loses nothing.
 */
export class TimelineControl {
  readonly store: StoreApi<TimelineState> = createStore<TimelineState>()(() => START);
  readonly #session: EngineSession;
  readonly #seeks: Latest<number>;
  readonly #previews: Latest<readonly Change[] | null>;
  readonly #choices: Latest<readonly number[]>;
  /** The chosen camera keys both sides know of. */
  #told = "";
  #copied: Copied | null = null;
  /** Changes of its own on their way: their answers tell what is new. */
  #own = 0;
  #reads = 0;

  constructor(session: EngineSession) {
    this.#session = session;
    this.#seeks = new Latest((time) => this.ask({ action: "seek", time }));
    this.#choices = new Latest((keys) => this.ask({ action: "show", keys: [...keys] }));
    this.#previews = new Latest((changes) =>
      this.ask({ action: "show", preview: changes === null ? null : { changes: [...changes] } }),
    );
  }

  get handle(): string | null {
    return this.store.getState().animation?.handle ?? null;
  }

  get fps(): number {
    return tourPrefsOf(this.#session).getState().fps;
  }

  /** Where the 3D view has the animation now. */
  #seen(handle: string): number {
    const s = this.#session;
    const here = s.store.getState().view3d?.tour?.handle === handle;
    return here ? (s.camera.getState().camera?.tourTime ?? 0) : 0;
  }

  /** Follows the camera and the drawing while the timeline is open. Returns the function that stops. */
  follow(handle: string | null): () => void {
    const s = this.#session;
    const { store } = this;
    if (handle !== store.getState().animation?.handle) {
      store.setState({
        ...START,
        look: store.getState().look,
        time: handle === null ? 0 : this.#seen(handle),
        animation: handle === null ? null : undefined,
      });
    }
    if (handle === null) return () => undefined;
    void this.#read(handle);
    const camera = s.camera.subscribe(({ camera }) => {
      const at = camera?.tourTime ?? null;
      // What the person drags is ahead of the picture.
      if (at === null || this.#seeks.busy || s.store.getState().view3d?.tour?.handle !== handle) return;
      // Nor does it run on once it was told to stop.
      if (aheadOf(s, handle)?.playing === false) return;
      if (Math.abs(at - store.getState().time) > 1e-6) store.setState({ time: at });
    });
    const delta = s.engine?.onDelta((d) => {
      const changed = d.committed.filter((c) => changesTours(c));
      if (changed.length === 0) return;
      const own =
        this.#own > 0 && changed.every((c) => c.kind === "execute" && c.id === "model3d.tour.change");
      if (!own) void this.#read(handle);
    });
    // A key chosen in the 3D view is chosen here, and the other way round.
    const view = s.store.subscribe(({ view3d }) => {
      const tour = view3d?.tour;
      if (tour?.handle !== handle) return;
      if (tour.look !== store.getState().look) store.setState({ look: tour.look });
      const keys = tour.keys.join();
      if (this.#choices.busy || keys === this.#told) return;
      this.#told = keys;
      this.choose(tour.keys.map(cameraMark));
    });
    const marks = store.subscribe(({ marks, animation }, was) => {
      if (marks === was.marks || !animation) return;
      const chosen = cameraKeys(animation, marks).map((k) => k.key);
      if (chosen.join() === this.#told) return;
      this.#told = chosen.join();
      void this.#choices.push(chosen);
    });
    return () => {
      camera();
      delta?.();
      view();
      marks();
    };
  }

  async #read(handle: string): Promise<void> {
    const mine = ++this.#reads;
    try {
      const value = await this.#session.runCommand("model3d.tour.keys", { tour: handle });
      if (mine === this.#reads) this.#take(value);
    } catch (e) {
      if (mine === this.#reads) this.store.setState({ error: errorText(e) });
    }
  }

  #take(value: JsonValue, marks?: Marks): void {
    const animation = animationOf(value);
    const old = this.store.getState();
    const known = new Set([
      ...animation.keys.map((k) => cameraMark(k.key)),
      ...animation.tracks.flatMap((t) => t.keys.map((_, i) => `${t.channel}:${i}`)),
    ]);
    const next = marks ?? new Set([...old.marks].filter((m) => known.has(m)));
    const end = Math.max(animation.seconds, 0);
    const { fitted } = old;
    const refit = fitted === null || end > fitted * 1.1 || end < fitted / 2;
    this.store.setState({
      animation,
      error: null,
      fitted: refit ? end : fitted,
      marks: next,
      gone: NOTHING,
      current:
        old.current !== null && next.has(old.current) ? old.current : (next.values().next().value ?? null),
      time: Math.min(old.time, end),
      part: old.part === null ? null : { from: Math.min(old.part.from, end), to: Math.min(old.part.to, end) },
    });
  }

  /** One `view3d.tour` request for this animation. */
  async ask(params: Tour3dParams): Promise<boolean> {
    const tour = this.handle;
    if (tour === null) return false;
    try {
      await this.#session.engine?.ext("view3d.tour", { tour, ...params });
      return true;
    } catch (e) {
      this.store.setState({ error: errorText(e) });
      return false;
    }
  }

  /**
   * Makes changes: one step of undo. Resolves whether they were made; the engine's reason is shown when not.
   * `keep` says what is chosen afterwards when it is not just the camera keys it was about.
   */
  async change(changes: readonly Change[], keep?: Keep, removes = false): Promise<boolean> {
    const tour = this.handle;
    if (tour === null || changes.length === 0) return false;
    // While keys are being taken away, the numbers of the others may soon be those of their neighbours.
    if (this.store.getState().gone.size > 0 && changes.some((c) => "keys" in c) && !removes) return false;
    const before = this.store.getState();
    this.store.setState({ busy: true });
    this.#own++;
    this.#reads++;
    try {
      const value = await this.#session.runCommand("model3d.tour.change", {
        tour,
        changes: changes as unknown as JsonValue,
        check: false,
      });
      const touched = touchedOf(value);
      const after = animationOf(value);
      // Who chose something else meanwhile keeps that, as long as the numbers still say the same keys.
      const chosen =
        this.store.getState().marks !== before.marks && after.keys.length === before.animation?.keys.length;
      const marks = keep?.(after, touched) ?? new Set(touched.map((n) => cameraMark(n)));
      this.#take(value, chosen ? undefined : marks);
      return true;
    } catch (e) {
      this.store.setState({ error: errorText(e) });
      return false;
    } finally {
      this.#own--;
      this.store.setState({ busy: false });
    }
  }

  /** Shows a drag here and in the 3D view; nothing is changed yet. */
  preview(draft: Draft): void {
    this.store.setState({ draft });
    void this.#previews.push(draft.changes);
  }

  /** Ends a drag: `keep` makes it, else everything is as before. */
  async settle(keep: boolean, marks?: Keep): Promise<void> {
    const { draft } = this.store.getState();
    if (draft === null) return;
    if (keep) await this.change(draft.changes, marks);
    this.store.setState({ draft: null });
    await this.#previews.push(null);
  }

  // ---------------- what is chosen ----------------

  choose(marks: Iterable<MarkId>, current?: MarkId | null): void {
    const next = new Set(marks);
    this.store.setState({ marks: next, current: current ?? next.values().next().value ?? null, error: null });
  }

  toggle(mark: MarkId): void {
    const next = new Set(this.store.getState().marks);
    if (!next.delete(mark)) next.add(mark);
    this.store.setState({ marks: next, current: mark });
  }

  /** Everything is in sight from now on. */
  fit(): void {
    this.store.setState((s) => ({ fitted: s.animation?.seconds ?? null }));
  }

  hover(key: number | null): void {
    if (this.store.getState().hover !== key) this.store.setState({ hover: key });
  }

  copy(): boolean {
    const { animation, marks } = this.store.getState();
    const copied = animation ? copy(animation, marks) : null;
    if (copied === null) return false;
    this.#copied = copied;
    return true;
  }

  async paste(): Promise<void> {
    const { animation, time } = this.store.getState();
    if (animation && this.#copied) await this.change(paste(animation, this.#copied, time));
  }

  // ---------------- the player ----------------

  get playing(): boolean {
    const ahead = aheadOf(this.#session, this.handle)?.playing ?? null;
    if (ahead !== null) return ahead;
    const t = this.#session.store.getState().view3d?.tour;
    return t?.playing === true && t.handle === this.handle;
  }

  async play(): Promise<void> {
    const { time, speed, repeat, part, animation } = this.store.getState();
    if (!animation) return;
    const range = repeat === "part" ? part : null;
    const [from, to] = range === null ? [0, animation.seconds] : [range.from, range.to];
    const inside = time >= from - 1e-6 && time < to - 1e-3;
    await this.#ahead(true, null, () =>
      this.ask({
        action: "play",
        time: inside ? time : from,
        speed,
        repeat: repeat !== "once",
        from: range?.from ?? null,
        to: range?.to ?? null,
      }),
    );
  }

  /** Shows it playing, or stopped, before the engine says so. */
  async #ahead(playing: boolean, time: number | null, send: () => Promise<boolean>): Promise<void> {
    const tour = this.handle;
    if (tour !== null) await goAhead(this.#session, { tour, playing, time }, send);
  }

  async #pause(): Promise<void> {
    const { handle } = this;
    await this.#ahead(false, null, () => this.ask({ action: "pause" }));
    // Where it stopped indeed.
    if (handle === null || handle !== this.handle || this.playing || this.#seeks.busy) return;
    this.store.setState({ time: this.#seen(handle) });
  }

  togglePlay(): void {
    if (this.playing) void this.#pause();
    else void this.play();
  }

  /** Changes how it plays; what plays goes on that way. */
  setPlay(change: Partial<Pick<TimelineState, "speed" | "repeat" | "part">>): void {
    this.store.setState(change);
    if (this.playing) void this.play();
  }

  look(look: "camera" | "free"): void {
    this.store.setState({ look });
    this.show();
  }

  /**
   * Shows the animation as the timeline looks at it. From outside, the engine flies to where the whole way
   * is in sight when it is not.
   */
  show(time?: number): void {
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const { look } = this.store.getState();
    void this.ask({ action: "show", look, still, ...(time === undefined ? {} : { time }) });
  }

  /** Moves the playhead; the 3D view follows as fast as it can. */
  seek(time: number): Promise<void> {
    const end = this.store.getState().animation?.seconds ?? 0;
    const to = Math.min(end, Math.max(0, time));
    this.store.setState({ time: to });
    // The engine stops it there.
    return this.#ahead(false, to, () => this.#seeks.push(to).then(() => true));
  }

  step(frames: number): void {
    const { fps } = this;
    void this.seek(toFrame(this.store.getState().time, fps) + frames / fps);
  }

  /** To the key before or after the playhead, which it chooses. */
  stepKey(way: 1 | -1): void {
    const { animation, time } = this.store.getState();
    if (!animation) return;
    const near = 0.5 / this.fps;
    const next =
      way > 0
        ? animation.keys.find((k) => k.time > time + near)
        : animation.keys.findLast((k) => k.time < time - near);
    if (next) this.goTo(next.key);
    else void this.seek(way > 0 ? animation.seconds : 0);
  }

  goTo(key: number): void {
    const k = this.store.getState().animation?.keys.find((x) => x.key === key);
    if (k === undefined) return;
    this.choose([cameraMark(key)]);
    void this.seek(k.time);
  }

  // ---------------- keys ----------------

  /** What the large button does where the playhead is. */
  place(): { kind: "new" | "next" | "take"; time: number; key: number } {
    const { animation, time } = this.store.getState();
    if (!animation) return { kind: "new", time: 0, key: 0 };
    const at = keyAt(animation, time, this.fps);
    const last = animation.keys.at(-1);
    if (last !== undefined && time >= last.time - 0.5 / this.fps) {
      const end = last.time + last.pause;
      if (time <= end + 0.5 / this.fps) return { kind: "next", time: end + NEXT_KEY, key: 0 };
    }
    return at === null ? { kind: "new", time, key: 0 } : { kind: "take", time, key: at.key };
  }

  /** The view as it is now, as a key where the playhead is (after the last one: some seconds later). */
  async addKey(): Promise<void> {
    if (this.handle === null) {
      await this.begin("model3d.tour.new", {});
      return;
    }
    const at = this.place();
    const change: Change =
      at.kind === "take"
        ? { do: "set", keys: [at.key], view: true }
        : { do: "add", time: at.time, view: true };
    if (await this.change([change])) await this.seek(at.time);
  }

  /** Takes the chosen keys away. */
  async removeChosen(ripple = false): Promise<void> {
    const { animation, marks, current, gone } = this.store.getState();
    if (!animation || marks.size === 0 || gone.size > 0) return;
    // They go at once, and come back if the engine does not take them away.
    this.store.setState({ gone: marks, marks: NOTHING, current: null });
    // Without a camera there is no animation.
    const all = animation.keys.every((k) => marks.has(cameraMark(k.key)));
    const done = all
      ? await this.begin("model3d.tour.delete", { tour: animation.handle })
      : await this.change(remove(animation, marks, ripple), () => new Set(), true);
    if (!done) this.store.setState({ gone: NOTHING, marks, current });
  }

  /** A command that makes an animation, or adds to one; the timeline goes on with it. */
  async begin(id: string, params: Record<string, JsonValue>): Promise<boolean> {
    this.store.setState({ busy: true, error: null });
    try {
      const made = asObject(await this.#session.runCommand(id, params));
      const tour = str(made.handle);
      if (tour !== "") tourPrefsOf(this.#session).setState({ tour });
      // A shot added to this one: its keys are chosen, and the view goes to where it begins.
      const added = touchedOf(made);
      if (tour === this.handle && added.length > 0) {
        this.#take(made, new Set(added.map(cameraMark)));
        this.goTo(added[0] ?? 1);
        this.choose(added.map(cameraMark));
      }
      return true;
    } catch (e) {
      // Who stopped it knows.
      if (!wasStopped(e)) this.store.setState({ error: errorText(e) });
      return false;
    } finally {
      this.store.setState({ busy: false });
    }
  }

  /** The value a row has at a moment. */
  async valueAt(channel: TrackChannel | string, time: number): Promise<number> {
    const tour = this.handle;
    if (tour === null) return 0;
    const answer = await this.#session.runCommand("model3d.tour.curves", {
      tour,
      channels: [channel],
      count: 2,
      from: time,
      to: Math.max(time, 1e-3),
    });
    const first = asObject(asArray(asObject(answer).channels)[0]);
    return num(asArray(first.values)[0], 0);
  }
}

const all = new WeakMap<EngineSession, TimelineControl>();

export function timelineOf(session: EngineSession): TimelineControl {
  let control = all.get(session);
  if (control === undefined) {
    control = new TimelineControl(session);
    all.set(session, control);
  }
  return control;
}
