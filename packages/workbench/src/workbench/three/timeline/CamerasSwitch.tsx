import { Checkbox } from "@bidcad/ui-kit";
import { useI18n } from "../../../i18n/index.ts";
import { useWaySwitch } from "./way.ts";

/** What of the cameras the 3D view draws, with the other things it shows or hides. */
export function CamerasSwitch() {
  const { t } = useI18n();
  const way = useWaySwitch();
  return (
    <div className="flex flex-col gap-1 border-b border-panel-border pb-2">
      <Checkbox checked={way.shown} onCheckedChange={(v) => way.show(v === true)}>
        {t("The way of the camera")}
      </Checkbox>
      <Checkbox checked={way.all} onCheckedChange={(v) => way.showAll(v === true)}>
        {t("All the cameras")}
      </Checkbox>
    </div>
  );
}
