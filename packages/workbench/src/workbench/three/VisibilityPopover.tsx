import type { View3dInfo } from "@bidcad/protocol";
import { Button, Checkbox } from "@bidcad/ui-kit";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useEngineLoad } from "../dialogs/common/useEngineLoad.ts";
import { view3dRequest } from "./actions.ts";
import { categoryName, categoryNames } from "./labels.ts";
import { loadScene } from "./queries.ts";
import { ToolPopover } from "./ToolPopover.tsx";
import { CamerasSwitch } from "./timeline/CamerasSwitch.tsx";

function Categories({ view }: { view: View3dInfo }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const names = categoryNames(t);
  const { state } = useEngineLoad(loadScene);
  if (state.status !== "ready") {
    return (
      <p role={state.status === "error" ? "alert" : "status"} className="text-ui text-text-dim">
        {state.status === "loading" ? t("Loading…") : state.message}
      </p>
    );
  }
  const hidden = view.hidden.categories;
  // What is hidden is listed too, or it could not be shown again.
  const present = [
    ...state.data.categories,
    ...hidden
      .filter((c) => !state.data.categories.some((p) => p.category === c))
      .map((category) => ({ category, count: 0 })),
  ];
  if (present.length === 0)
    return <p className="text-ui text-text-dim">{t("There are no 3D objects yet.")}</p>;
  const hide = (categories: string[]) =>
    void view3dRequest(session, "view3d.hide", { ...view.hidden, categories });
  const count = new Intl.NumberFormat(locale);
  return (
    <div className="flex flex-col gap-2">
      <ul className="flex flex-col gap-1">
        {present.map(({ category, count: n }) => (
          <li key={category} className="flex items-center justify-between gap-2">
            <Checkbox
              checked={!hidden.includes(category)}
              onCheckedChange={(v) =>
                hide(v === true ? hidden.filter((c) => c !== category) : [...hidden, category])
              }
            >
              {categoryName(names, category)}
            </Checkbox>
            <span className="text-xs text-text-faint">{count.format(n)}</span>
          </li>
        ))}
      </ul>
      <Button
        disabled={hidden.length === 0 && view.hidden.handles.length === 0 && view.hidden.layers.length === 0}
        onClick={() =>
          void view3dRequest(session, "view3d.hide", { categories: [], layers: [], handles: [] })
        }
      >
        {t("Show all")}
      </Button>
    </div>
  );
}

export function VisibilityPopover() {
  const { t } = useI18n();
  const view = useEngineState((s) => s.view3d);
  return (
    <ToolPopover icon="visibility" label={t("Show or hide")}>
      {() =>
        view === null ? null : (
          <div className="flex flex-col gap-2">
            <CamerasSwitch />
            <Categories view={view} />
          </div>
        )
      }
    </ToolPopover>
  );
}
