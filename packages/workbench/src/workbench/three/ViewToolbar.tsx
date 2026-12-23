import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useDialogs } from "../dialogs/DialogsProvider.tsx";
import { LevelPopover } from "./LevelPopover.tsx";
import { ModeSwitch } from "./ModeSwitch.tsx";
import { ProblemsPopover } from "./ProblemsPopover.tsx";
import { SectionPopover } from "./SectionPopover.tsx";
import { StylePopover } from "./StylePopover.tsx";
import { SunPopover } from "./SunPopover.tsx";
import { StoreysButton } from "./storeys/StoreysButton.tsx";
import { ToolButton } from "./ToolPopover.tsx";
import { TimelineButton } from "./timeline/TimelineButton.tsx";
import { ViewsPopover } from "./ViewsPopover.tsx";
import { VisibilityPopover } from "./VisibilityPopover.tsx";

const SEPARATOR = (
  <span aria-hidden="true" className="mx-0.5 h-6 w-px self-center bg-panel-border @max-4xl:hidden" />
);

/** The buttons of the 3D view: how to look at the model, what to show, pictures and files. Moving is beside the view cube. */
export function ViewToolbar() {
  const { t } = useI18n();
  const session = useEngineSession();
  const dialogs = useDialogs();
  const parallel = useStore(session.camera, (s) => s.camera?.parallel ?? false);
  const panel = useStore(session.three, (s) => s.panel);
  // The traced picture shows the whole model.
  const rendered = useEngineState(
    (s) => s.view3d?.mode === "rendered" && s.view3d.sectionBox === null && s.view3d.sectionPlane === null,
  );
  const toggle = (next: "components" | "materials" | "render" | "colour" | "tours" | "storeys") =>
    session.three.setState({ panel: panel === next ? null : next });
  const home = () =>
    void session
      .executeCommand("view3d.standard", { view: "southWest" })
      .then(() => session.executeCommand("view3d.fit", {}));
  return (
    <div
      role="toolbar"
      aria-label={t("3D view tools")}
      className="pointer-events-auto flex max-w-full flex-wrap items-center justify-center gap-0.5 rounded-bc border border-panel-border bg-chrome-alt/95 p-1 shadow-lg"
    >
      <ModeSwitch />
      <StylePopover />
      {SEPARATOR}
      <ToolButton icon="view-home" label={t("Home view")} onClick={home} />
      <ViewsPopover />
      <ToolButton
        icon="perspective"
        label={t("Parallel projection")}
        aria-pressed={parallel}
        onClick={() => void session.executeCommand("view3d.camera", { parallel: !parallel })}
      />
      {SEPARATOR}
      <StoreysButton open={panel === "storeys"} onClick={() => toggle("storeys")} />
      <LevelPopover />
      {rendered ? null : <SectionPopover />}
      <VisibilityPopover />
      <SunPopover />
      {SEPARATOR}
      <ToolButton
        icon="furniture"
        label={t("Components")}
        aria-pressed={panel === "components"}
        onClick={() => toggle("components")}
      />
      <ToolButton
        icon="material"
        label={t("Materials")}
        aria-pressed={panel === "materials"}
        onClick={() => toggle("materials")}
      />
      <ProblemsPopover />
      {/* A palette wraps the tools onto two rows: no divider at the start of the second. */}
      {panel === null ? SEPARATOR : null}
      <ToolButton
        icon="render"
        label={t("Render a picture")}
        text={t("Render")}
        aria-pressed={panel === "render"}
        onClick={() => toggle("render")}
      />
      <ToolButton
        icon="picture-colour"
        label={t("Colour of the pictures")}
        aria-pressed={panel === "colour"}
        onClick={() => toggle("colour")}
      />
      <ToolButton
        icon="tour"
        label={t("Camera tours and videos")}
        aria-pressed={panel === "tours"}
        onClick={() => toggle("tours")}
      />
      <TimelineButton />
      <ToolButton
        icon="export-3d"
        label={t("Export the 3D model")}
        onClick={() => dialogs.open({ kind: "export3d" })}
      />
    </div>
  );
}
