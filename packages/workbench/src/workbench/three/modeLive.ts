import { type EngineApi, LiveRender, type LiveRenderState } from "@bidcad/engine-client";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { EngineSession, EngineState } from "../../engine/index.ts";
import { is3d } from "./actions.ts";
import { shelfOf } from "./renderQueue.ts";

/** What the live picture does now; `null` when the mode is another one. */
export type LiveStore = StoreApi<{ live: LiveRenderState | null }>;

const stores = new WeakMap<EngineSession, LiveStore>();

export function liveOf(session: EngineSession): LiveStore {
  let store = stores.get(session);
  if (store === undefined) {
    store = createStore<{ live: LiveRenderState | null }>()(() => ({ live: null }));
    stores.set(session, store);
  }
  return store;
}

interface LiveTries {
  /** Show the live picture with another grade (JSON) than the drawing has; `null`: with that again. */
  grade: (grade: string | null) => void;
  /** Its light, for the darkroom. */
  light: LiveRender["light"];
}
const tries = new WeakMap<EngineSession, LiveTries>();

/** What the Colour palette asks of the live picture; `undefined` when there is none. */
export const liveTries = (session: EngineSession): LiveTries | undefined => tries.get(session);

/** The traced picture shows the whole model: a cut one stays drawn. */
export const isCut = (s: Pick<EngineState, "view3d">) =>
  s.view3d !== null && (s.view3d.sectionBox !== null || s.view3d.sectionPlane !== null);

/**
 * Keeps the 3D view a traced picture while its mode is Rendered. Returns the function that stops, and gives
 * the graphics card back.
 */
export function keepLive(
  session: EngineSession,
  create: (engine: EngineApi) => LiveRender = (engine) =>
    new LiveRender(engine, { shelf: shelfOf(session).shelf }),
): () => void {
  const store = liveOf(session);
  tries.set(session, {
    grade: (grade) => live?.render.tryGrade(grade),
    light: async () => (await live?.render.light()) ?? null,
  });
  let live: { engine: EngineApi; render: LiveRender } | null = null;
  const end = () => {
    live?.render.close();
    live = null;
    store.setState({ live: null });
  };
  const follow = (s: EngineState) => {
    const { engine } = session;
    if (live !== null && live.engine !== engine) end();
    const wanted =
      s.status === "ready" && is3d(s) && s.view3d?.mode === "rendered" && !isCut(s) && s.view3d.objects > 0;
    if (!wanted || engine === null || s.view3d === null) {
      if (live !== null) {
        live.render.want(false);
        store.setState({ live: null });
      }
      return;
    }
    if (live === null) {
      shelfOf(session).watch(engine);
      const render = create(engine);
      render.onState((state) => store.setState({ live: state.phase === "off" ? null : state }));
      const { camera } = session.camera.getState();
      if (camera !== null) render.look(camera);
      live = { engine, render };
    }
    live.render.want(true, s.view3d.metresPerUnit, !s.view3d.building);
  };
  const stop = session.store.subscribe(follow);
  follow(session.store.getState());
  return () => {
    stop();
    end();
    tries.delete(session);
  };
}
