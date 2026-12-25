import { cx } from "@bidcad/ui-kit";
import { type ReactNode, useRef, useState } from "react";
import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useDialogs } from "../dialogs/DialogsProvider.tsx";
import { HandleSwitch } from "./HandleSwitch.tsx";
import { LevelPopover } from "./LevelPopover.tsx";
import { ModeSwitch } from "./ModeSwitch.tsx";
import { useOneRow } from "./oneRow.ts";
import { ProblemsPopover } from "./ProblemsPopover.tsx";
import { SectionPopover } from "./SectionPopover.tsx";
import { StylePopover } from "./StylePopover.tsx";
import { SunPopover } from "./SunPopover.tsx";
import { StoreysButton } from "./storeys/StoreysButton.tsx";
import { ToolButton } from "./ToolPopover.tsx";
import { TimelineButton } from "./timeline/TimelineButton.tsx";
import { ViewsPopover } from "./ViewsPopover.tsx";
import { VisibilityPopover } from "./VisibilityPopover.tsx";

const LINE = <span aria-hidden="true" className="mx-0.5 h-6 w-px self-center bg-panel-border" />;
/** No room for it in the one row, but still to be measured. */
const AWAY = "invisible absolute top-0 left-0";

/** The buttons of the 3D view: how to look at the model, what to show, pictures and files. Moving is beside the view cube.
 * `low`: over a view with little height they take `rows` at most, and only what has no room there is behind a
 * button; in a `flat` one all of them are then in one row, which scrolls. */
export function ViewToolbar({
  low = false,
  flat = false,
  rows = 1,
}: {
  low?: boolean;
  flat?: boolean;
  rows?: number;
}) {
  const { t } = useI18n();
  const session = useEngineSession();
  const dialogs = useDialogs();
  const parallel = useStore(session.camera, (s) => s.camera?.parallel ?? false);
  const panel = useStore(session.three, (s) => s.panel);
  // The traced picture shows the whole model.
  const rendered = useEngineState(
    (s) => s.view3d?.mode === "rendered" && s.view3d.sectionBox === null && s.view3d.sectionPlane === null,
  );
  const bar = useRef<HTMLDivElement>(null);
  const [all, setAll] = useState(false);
  const over = useOneRow(bar, low && !all, rows);
  const toggle = (next: "components" | "materials" | "render" | "colour" | "tours" | "storeys") =>
    session.three.setState({ panel: panel === next ? null : next });
  const home = () =>
    void session
      .executeCommand("view3d.standard", { view: "southWest" })
      .then(() => session.executeCommand("view3d.fit", {}));
  /** In their order, by name; the ones without anything are the lines between the groups. */
  const tools: readonly (readonly [string, ReactNode])[] = [
    ["modes", <ModeSwitch key="modes" />],
    ["style", <StylePopover key="style" />],
    ["handle", <HandleSwitch key="handle" />],
    ["line1", null],
    ["view-home", <ToolButton key="view-home" icon="view-home" label={t("Home view")} onClick={home} />],
    ["views", <ViewsPopover key="views" />],
    [
      "perspective",
      <ToolButton
        key="perspective"
        icon="perspective"
        label={t("Parallel projection")}
        aria-pressed={parallel}
        onClick={() => void session.executeCommand("view3d.camera", { parallel: !parallel })}
      />,
    ],
    ["line2", null],
    ["storeys", <StoreysButton key="storeys" open={panel === "storeys"} onClick={() => toggle("storeys")} />],
    ["levels", <LevelPopover key="levels" />],
    ...(rendered ? [] : [["section", <SectionPopover key="section" />] as const]),
    ["visibility", <VisibilityPopover key="visibility" />],
    ["sun", <SunPopover key="sun" />],
    ["line3", null],
    [
      "furniture",
      <ToolButton
        key="furniture"
        icon="furniture"
        label={t("Components")}
        aria-pressed={panel === "components"}
        onClick={() => toggle("components")}
      />,
    ],
    [
      "material",
      <ToolButton
        key="material"
        icon="material"
        label={t("Materials")}
        aria-pressed={panel === "materials"}
        onClick={() => toggle("materials")}
      />,
    ],
    ["problems", <ProblemsPopover key="problems" />],
    ...(panel === null ? [["line4", null] as const] : []),
    [
      "render",
      <ToolButton
        key="render"
        icon="render"
        label={t("Render a picture")}
        text={t("Render")}
        aria-pressed={panel === "render"}
        onClick={() => toggle("render")}
      />,
    ],
    [
      "picture-colour",
      <ToolButton
        key="picture-colour"
        icon="picture-colour"
        label={t("Colour of the pictures")}
        aria-pressed={panel === "colour"}
        onClick={() => toggle("colour")}
      />,
    ],
    [
      "tour",
      <ToolButton
        key="tour"
        icon="tour"
        label={t("Camera tours and videos")}
        aria-pressed={panel === "tours"}
        onClick={() => toggle("tours")}
      />,
    ],
    ["timeline", <TimelineButton key="timeline" />],
    [
      "export-3d",
      <ToolButton
        key="export-3d"
        icon="export-3d"
        label={t("Export the 3D model")}
        onClick={() => dialogs.open({ kind: "export3d" })}
      />,
    ],
  ];
  return (
    <div
      ref={bar}
      role="toolbar"
      aria-label={t("3D view tools")}
      className={cx(
        "pointer-events-auto relative flex max-w-full items-center gap-0.5 @max-[69rem]:gap-x-0 rounded-bc border border-panel-border bg-chrome-alt/95 p-1 shadow-lg",
        flat && all ? "overflow-x-auto *:shrink-0" : "flex-wrap justify-center",
      )}
    >
      {tools.map(([name, tool]) => (
        <div
          key={name}
          data-tool={name}
          className={cx("flex", tool === null && "@max-[69rem]:hidden", over.has(name) && AWAY)}
        >
          {tool ?? LINE}
        </div>
      ))}
      {low ? (
        <div data-more className={cx("flex", over.size === 0 && !all && AWAY)}>
          <ToolButton
            icon="more"
            label={all ? t("Fewer tools") : t("More tools")}
            aria-expanded={all}
            onClick={() => setAll(!all)}
          />
        </div>
      ) : null}
    </div>
  );
}
