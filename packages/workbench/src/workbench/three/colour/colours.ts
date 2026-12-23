import type { EngineApi, JsonValue, StateDelta } from "@bidcad/engine-client";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession } from "../../../engine/index.ts";
import { asObject } from "../../dialogs/common/json.ts";
import { liveTries } from "../modeLive.ts";
import { type RenderPicture, type RenderQueue, renderQueueOf } from "../renderQueue.ts";
import { type Grade, type GradeReport, gradeReport, gradeText } from "./grades.ts";

/*
 * The colour of finished pictures, beside the session: whose it is, what the drawing has, and what is being
 * tried. The drawing is the truth (`render.grade`): pictures follow it, so undo reaches them too.
 */

export interface ColourState extends GradeReport {
  /** Whose pictures: "" is every one without a grade of its own, else the handle of a camera or an animation. */
  target: string;
  /** The picture looked at, by its number in the queue; `null`: the 3D view. */
  picture: number | null;
  /** What the drawing has is known. */
  ready: boolean;
  /** What somebody tries while a slider moves; the drawing has it when the slider is let go. */
  draft: Grade | null;
  /** Beside the picture as it was made. */
  compare: boolean;
  /** The light of the 3D view in the darkroom, for the previews of the looks. */
  view: number | null;
}

/** Whether a command that was run only asked what colours there are, as `Colours` does. */
const asks = (c: StateDelta["committed"][number]): boolean =>
  c.kind === "execute" &&
  c.id === "render.grade" &&
  Object.keys(asObject(c.params)).every((k) => k === "target");

/** Several changes in a row are read once. */
const REST_MS = 30;

export class Colours {
  readonly store: StoreApi<ColourState> = createStore<ColourState>()(() => ({
    target: "",
    picture: null,
    ready: false,
    grade: {},
    own: false,
    others: [],
    draft: null,
    compare: false,
    view: null,
  }));
  readonly #session: EngineSession;
  readonly queue: RenderQueue;
  #watched: EngineApi | null = null;
  #timer: ReturnType<typeof setTimeout> | null = null;
  #asked = 0;

  constructor(session: EngineSession) {
    this.#session = session;
    this.queue = renderQueueOf(session);
    // A new finished picture may have been made with colours that changed meanwhile.
    this.queue.store.subscribe((s, before) => {
      const kept = (all: readonly RenderPicture[]) => all.filter((p) => p.kept !== null).length;
      const { picture } = this.store.getState();
      if (picture !== null && !s.pictures.some((p) => p.id === picture))
        this.store.setState({ picture: null });
      if (kept(s.pictures) > kept(before.pictures)) this.refresh();
    });
  }

  /** Watch the pictures of a target; `picture`: this one of them. */
  choose(target: string, picture?: number | null): void {
    const own = picture ?? this.latest(target)?.id ?? null;
    const same = this.store.getState().target === target;
    this.store.setState({ target, picture: own, draft: null, ...(same ? {} : { ready: false }) });
    this.refresh();
  }

  /** The newest finished picture of a target whose light is kept. */
  latest(target: string): RenderPicture | null {
    const all = this.queue.store.getState().pictures;
    return all.findLast((p) => p.kept !== null && (p.options.camera ?? "") === target) ?? null;
  }

  /** What the drawing says now, for the palette and for every picture whose light is kept. */
  refresh(): void {
    this.#watch();
    if (this.#timer !== null) return;
    this.#timer = setTimeout(() => {
      this.#timer = null;
      void this.#read();
    }, REST_MS);
  }

  #watch(): void {
    const { engine } = this.#session;
    if (engine === null || engine === this.#watched) return;
    this.#watched = engine;
    engine.onDelta((d) => {
      if (d.docs !== undefined || d.activeDoc !== undefined || !d.committed.every(asks)) this.refresh();
    });
  }

  async #read(): Promise<void> {
    const run = ++this.#asked;
    const pictures = this.queue.store.getState().pictures.filter((p) => p.kept !== null);
    const { target } = this.store.getState();
    for (const t of new Set([target, ...pictures.map((p) => p.options.camera ?? "")])) {
      let report: GradeReport;
      try {
        report = gradeReport(await this.#session.runCommand("render.grade", t === "" ? {} : { target: t }));
      } catch {
        // The camera is gone: its pictures stay as they are.
        if (t !== "" && t === this.store.getState().target) this.choose("");
        continue;
      }
      if (run !== this.#asked) return;
      this.#told(t, report);
    }
  }

  #told(target: string, report: GradeReport): void {
    if (target === this.store.getState().target) this.store.setState({ ...report, ready: true });
    for (const p of this.queue.store.getState().pictures)
      if (p.kept !== null && (p.options.camera ?? "") === target)
        this.queue.setGrade(p.id, gradeText(report.grade));
  }

  /** Show a grade without keeping it; `null`: that of the drawing again. */
  try(draft: Grade | null): void {
    this.store.setState({ draft });
    this.#live();
  }

  setCompare(compare: boolean): void {
    this.store.setState({ compare });
    this.#live();
  }

  /** What the live picture shows: it has the colours of the drawing, and one of its own nowhere else. */
  #live(): void {
    const { draft, compare, picture, target } = this.store.getState();
    const mine = picture === null && target === "";
    liveTries(this.#session)?.grade(!mine ? null : compare ? "" : draft === null ? null : gradeText(draft));
  }

  /** Keep a grade in the drawing, one undo step. */
  keep(grade: Grade): Promise<void> {
    this.try(grade);
    return this.run("render.grade", { grade });
  }

  /** A command about the grade of the target. Rejects with the engine's refusal. */
  async run(id: "render.grade" | "render.look", params: { [key: string]: JsonValue }): Promise<void> {
    this.#watch();
    const { target } = this.store.getState();
    const tried = this.store.getState().draft;
    try {
      const answer = await this.#session.runCommand(id, target === "" ? params : { target, ...params });
      this.#asked += 1;
      this.#told(target, gradeReport(answer));
    } finally {
      // (Unless something newer is tried by now. A slider also tells its last value after it is let go.)
      const { draft } = this.store.getState();
      if (draft !== null && tried !== null && gradeText(draft) === gradeText(tried)) this.try(null);
    }
  }

  /** The palette closed. */
  leave(): void {
    this.store.setState({ draft: null, compare: false });
    liveTries(this.#session)?.grade(null);
    const { view } = this.store.getState();
    if (view !== null) this.queue.darkroom.forget(view);
    this.store.setState({ view: null });
  }

  /** Bring the light of the live picture to the darkroom, as far as it is. */
  async takeView(): Promise<void> {
    const kept = await liveTries(this.#session)?.light();
    if (!kept) return;
    const { view } = this.store.getState();
    if (view !== null) this.queue.darkroom.forget(view);
    this.store.setState({ view: this.queue.darkroom.open(kept.width, kept.height, kept.light) });
  }
}

const all = new WeakMap<EngineSession, Colours>();

export function coloursOf(session: EngineSession): Colours {
  let own = all.get(session);
  if (own === undefined) {
    own = new Colours(session);
    all.set(session, own);
  }
  return own;
}

/** The light in the darkroom that the palette works with; `null`: there is none. */
export const lightOf = (s: ColourState, pictures: readonly RenderPicture[]): number | null =>
  s.picture === null
    ? s.target === ""
      ? s.view
      : null
    : (pictures.find((p) => p.id === s.picture)?.kept ?? null);
