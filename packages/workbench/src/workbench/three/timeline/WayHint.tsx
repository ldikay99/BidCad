import { Icon, IconButton } from "@bidcad/ui-kit";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { timelineOf } from "./control.ts";
import { timelinePrefsOf } from "./prefs.ts";
import { useWaySwitch } from "./way.ts";

/** The first time the way of the camera is seen: that it can be dragged. */
export function WayHint() {
  const { t } = useI18n();
  const session = useEngineSession();
  const prefs = timelinePrefsOf(session);
  const wanted = useStore(prefs, (s) => s.open && !s.knowsLine);
  const line = useStore(timelineOf(session).store, (s) => (s.animation?.keys.length ?? 0) > 1);
  // Through the camera and while walking there is no line to take hold of; the plan beside it has one.
  const still = useEngineState(({ view3d }) => {
    const tour = view3d?.tour;
    return (
      tour?.playing === false && ((tour.look === "free" && !view3d?.walking) || view3d?.split?.shown === true)
    );
  });
  const { shown } = useWaySwitch();
  if (!wanted || !line || !still || !shown) return null;
  return (
    <p
      role="status"
      className="pointer-events-auto flex items-center gap-1.5 rounded-bc border border-panel-border bg-chrome-alt/95 py-0.5 ps-2 pe-0.5 text-xs shadow-lg"
    >
      <Icon name="camera-way" size={16} className="text-accent" />
      {t("Drag the line to change the way")}
      <IconButton
        icon="close"
        iconSize={12}
        label={t("Got it")}
        onClick={() => prefs.setState({ knowsLine: true })}
      />
    </p>
  );
}
