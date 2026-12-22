import type { Box3, Point3, Section3dParams, View3dInfo } from "@bidcad/protocol";
import { Button, Checkbox, Slider } from "@bidcad/ui-kit";
import { type EngineSession, useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { view3dRequest } from "./actions.ts";
import { lengthText } from "./lengths.ts";
import { ToolPopover } from "./ToolPopover.tsx";

/** The categories that hide the inside of a house. */
export const ROOF_CATEGORIES: readonly string[] = ["roof", "ceiling"];

/** Whether the roofs and ceilings are all hidden. */
export function roofIsOff(view: View3dInfo | null): boolean {
  return view !== null && ROOF_CATEGORIES.every((c) => view.hidden.categories.includes(c));
}

export function setRoofOff(session: EngineSession, view: View3dInfo, off: boolean): Promise<boolean> {
  const others = view.hidden.categories.filter((c) => !ROOF_CATEGORIES.includes(c));
  return view3dRequest(session, "view3d.hide", {
    ...view.hidden,
    categories: off ? [...others, ...ROOF_CATEGORIES] : others,
  });
}

const UP: Point3 = { x: 0, y: 0, z: 1 };
type Axis = "x" | "y" | "z";

/** A section box or plane replaces what was there: the other one is sent along. */
function send(session: EngineSession, view: View3dInfo, patch: Section3dParams) {
  return view3dRequest(session, "view3d.section", {
    box: view.sectionBox,
    plane: view.sectionPlane,
    ...patch,
  });
}

function Cuts({ view }: { view: View3dInfo }) {
  const { t, locale } = useI18n();
  const session = useEngineSession();
  const bounds = view.bounds;
  const length = (v: number) => t("{n} m", { n: lengthText(v, view.metresPerUnit, locale) });
  if (bounds === null) {
    return <p className="text-ui text-text-dim">{t("Show some 3D objects before cutting them.")}</p>;
  }
  const step = (axis: Axis) => (bounds.max[axis] - bounds.min[axis]) / 200 || 1;
  const height = view.sectionPlane === null ? bounds.max.z : view.sectionPlane.point.z;
  const box = view.sectionBox;
  const setBoxMax = (axis: Axis, value: number) => {
    const base: Box3 = box ?? bounds;
    void send(session, view, { box: { min: base.min, max: { ...base.max, [axis]: value } } });
  };
  const boxLabels: Record<Axis, string> = {
    x: t("Cut from the right"),
    y: t("Cut from the back"),
    z: t("Cut from the top"),
  };
  return (
    <div className="flex flex-col gap-3">
      <Checkbox checked={roofIsOff(view)} onCheckedChange={(v) => void setRoofOff(session, view, v === true)}>
        {t("Cut the roof off (hide roofs and ceilings)")}
      </Checkbox>

      <div className="flex flex-col gap-1">
        <Checkbox
          checked={view.sectionPlane !== null}
          onCheckedChange={(v) =>
            void send(session, view, {
              plane:
                v === true
                  ? { point: { ...bounds.min, z: (bounds.min.z + bounds.max.z) / 2 }, normal: UP }
                  : null,
            })
          }
        >
          {t("Cut at a height")}
        </Checkbox>
        {view.sectionPlane === null ? null : (
          <div className="flex items-center gap-2">
            <Slider
              label={t("Cut height")}
              min={bounds.min.z}
              max={bounds.max.z}
              step={step("z")}
              value={height}
              valueText={length(height - bounds.min.z)}
              onValueChange={(z) =>
                void send(session, view, { plane: { point: { ...bounds.min, z }, normal: UP } })
              }
            />
            <span className="w-14 shrink-0 text-end text-xs text-text-dim">
              {length(height - bounds.min.z)}
            </span>
          </div>
        )}
      </div>

      <div className="flex flex-col gap-1">
        <Checkbox
          checked={box !== null}
          onCheckedChange={(v) => void send(session, view, { box: v === true ? bounds : null })}
        >
          {t("Section box")}
        </Checkbox>
        {box === null
          ? null
          : (["x", "y", "z"] as const).map((axis) => (
              <div key={axis} className="flex flex-col">
                <span className="text-xs text-text-dim">{boxLabels[axis]}</span>
                <Slider
                  label={boxLabels[axis]}
                  min={bounds.min[axis] + step(axis)}
                  max={bounds.max[axis]}
                  step={step(axis)}
                  value={box.max[axis]}
                  valueText={length(box.max[axis] - bounds.min[axis])}
                  onValueChange={(value) => setBoxMax(axis, value)}
                />
              </div>
            ))}
      </div>
      <Button
        disabled={view.sectionBox === null && view.sectionPlane === null && !roofIsOff(view)}
        onClick={() => {
          void send(session, view, { box: null, plane: null }).then(() => {
            const next = session.store.getState().view3d;
            if (next !== null && roofIsOff(next)) void setRoofOff(session, next, false);
          });
        }}
      >
        {t("Show everything again")}
      </Button>
    </div>
  );
}

export function SectionPopover() {
  const { t } = useI18n();
  const view = useEngineState((s) => s.view3d);
  return (
    <ToolPopover icon="section-cut" label={t("Cut the model")} wide>
      {() => (view === null ? null : <Cuts view={view} />)}
    </ToolPopover>
  );
}
