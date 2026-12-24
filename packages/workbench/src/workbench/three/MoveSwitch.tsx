import { cx, Icon, type IconName } from "@bidcad/ui-kit";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { view3dRequest } from "./actions.ts";
import { SEGMENT } from "./ViewSwitch.tsx";

/**
 * The two ways to be in the 3D view, always in sight beside the switch of the views: looking from outside
 * with the camera, or walking inside like a person. Hidden where there is nothing to walk in; in a narrow view
 * they are pictures only.
 */
export function MoveSwitch() {
  const { t } = useI18n();
  const session = useEngineSession();
  const drawn = useEngineState((s) => (s.view3d?.objects ?? 0) > 0);
  const walking = useEngineState((s) => s.view3d?.walking ?? false);
  if (!drawn) return null;
  const segment = (icon: IconName, text: string, title: string, on: boolean, walk: boolean) => (
    <button
      type="button"
      aria-pressed={on}
      aria-label={text}
      title={title}
      className={cx(...SEGMENT)}
      onClick={() => {
        if (!on) void view3dRequest(session, "view3d.walk", { on: walk });
      }}
    >
      <Icon name={icon} size={16} />
      <span aria-hidden="true" className="hidden @min-[42rem]:inline">
        {text}
      </span>
    </button>
  );
  return (
    <fieldset
      aria-label={t("How to move in 3D")}
      className="m-0 flex shrink-0 overflow-hidden rounded-bc border border-field-border bg-chrome-alt p-0"
    >
      {segment("orbit", t("Camera"), t("Look at the model from outside"), !walking, false)}
      {segment("walk", t("Walk inside"), t("Stand in a room and walk"), walking, true)}
    </fieldset>
  );
}
