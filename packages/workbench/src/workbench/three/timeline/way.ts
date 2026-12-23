import type { View3dOptions } from "@bidcad/protocol";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { view3dRequest } from "../actions.ts";

type Shown = Partial<Pick<View3dOptions, "cameras" | "path">>;

/** What is drawn of the cameras: the way of the animation with its keys, and all the saved cameras. */
export function useWaySwitch() {
  const session = useEngineSession();
  const options = useEngineState((s) => s.view3d?.options ?? null);
  const set = (shown: Shown) => {
    if (options !== null) void view3dRequest(session, "view3d.options", { ...options, ...shown });
  };
  const all = options?.cameras === "all";
  const path = options?.path ?? false;
  return {
    shown: path,
    all,
    show: (on: boolean) => set({ path: on, cameras: all ? "all" : on ? "active" : "none" }),
    showAll: (on: boolean) => set({ cameras: on ? "all" : path ? "active" : "none" }),
  };
}
