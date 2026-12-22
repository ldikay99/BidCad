import { useStore } from "zustand";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { useDialogs } from "../dialogs/DialogsProvider.tsx";
import { view3dRequest } from "./actions.ts";
import { LevelPopover } from "./LevelPopover.tsx";
import { ProblemsPopover } from "./ProblemsPopover.tsx";
import { SectionPopover } from "./SectionPopover.tsx";
import { StylePopover } from "./StylePopover.tsx";
import { SunPopover } from "./SunPopover.tsx";
import { ToolButton } from "./ToolPopover.tsx";
import { ViewsPopover } from "./ViewsPopover.tsx";
import { VisibilityPopover } from "./VisibilityPopover.tsx";

const SEPARATOR = <span aria-hidden="true" className="mx-0.5 h-6 w-px self-center bg-panel-border" />;

/** The buttons of the 3D view: how to look at the model, what to show, walking, pictures and files. */
export function ViewToolbar() {
  const { t } = useI18n();
  const session = useEngineSession();
  const dialogs = useDialogs();
  const walking = useEngineState((s) => s.view3d?.walking ?? false);
  const parallel = useStore(session.camera, (s) => s.camera?.parallel ?? false);
  const panel = useStore(session.three, (s) => s.panel);
  const toggle = (next: "components" | "materials" | "render") =>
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
      <ToolButton icon="view-home" label={t("Home view")} onClick={home} />
      <ToolButton
        icon="view-fit"
        label={t("Show everything")}
        onClick={() => void session.executeCommand("view3d.fit", {})}
      />
      <ViewsPopover />
      <ToolButton
        icon="perspective"
        label={t("Parallel projection")}
        aria-pressed={parallel}
        onClick={() => void session.executeCommand("view3d.camera", { parallel: !parallel })}
      />
      <StylePopover />
      {SEPARATOR}
      <LevelPopover />
      <SectionPopover />
      <VisibilityPopover />
      <SunPopover />
      <ToolButton
        icon="walk"
        label={t("Walk through")}
        aria-pressed={walking}
        onClick={() => void view3dRequest(session, "view3d.walk", { on: !walking })}
      />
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
        icon="export-3d"
        label={t("Export the 3D model")}
        onClick={() => dialogs.open({ kind: "export3d" })}
      />
    </div>
  );
}
