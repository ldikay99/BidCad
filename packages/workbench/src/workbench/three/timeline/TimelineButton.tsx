import { useStore } from "zustand";
import { useEngineSession } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { ToolButton } from "../ToolPopover.tsx";
import { timelinePrefsOf } from "./prefs.ts";

/** Opens and closes the timeline, from the tools of the 3D view. */
export function TimelineButton() {
  const { t } = useI18n();
  const prefs = timelinePrefsOf(useEngineSession());
  const open = useStore(prefs, (s) => s.open);
  return (
    <ToolButton
      icon="timeline"
      label={t("Animation timeline")}
      aria-pressed={open}
      onClick={() => prefs.setState({ open: !open })}
    />
  );
}
