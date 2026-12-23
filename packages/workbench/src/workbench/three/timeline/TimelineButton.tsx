import { useI18n } from "../../../i18n/index.ts";
import { ToolButton } from "../ToolPopover.tsx";
import { useTimelineRegion } from "./region.ts";

/** Opens and closes the timeline, from the tools of the 3D view. */
export function TimelineButton() {
  const { t } = useI18n();
  const region = useTimelineRegion();
  return (
    <ToolButton
      icon="timeline"
      label={t("Animation timeline")}
      aria-pressed={region.open}
      onClick={region.toggle}
    />
  );
}
