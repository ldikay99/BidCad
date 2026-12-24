import { Suspense, useEffect } from "react";
import { useEngineState } from "../../engine/index.ts";
import { ErrorBoundary } from "../ErrorBoundary.tsx";
import { PdfHost } from "../pdf/PdfHost.tsx";
import { useCurrentDialog, useDialogs } from "./DialogsProvider.tsx";
import { useExportTypedCommands } from "./export/typed.ts";
import { FontsWatcher } from "./fonts/FontsWatcher.tsx";
import { preloadAllowed, preloadable, preloadWhenIdle } from "./preload.ts";

/*
 * Every dialog is its own chunk, never part of the workbench shell. A production build loads them in idle
 * time once the engine is up (most used first), so even a dialog's first opening shows it at once; until
 * then (or when the browser saves data) a dialog loads when it is first opened.
 */
const NewDrawingDialog = preloadable(() =>
  import("./new/NewDrawingDialog.tsx").then((m) => ({ default: m.NewDrawingDialog })),
);
const OptionsDialog = preloadable(() =>
  import("./options/OptionsDialog.tsx").then((m) => ({ default: m.OptionsDialog })),
);
const DraftingSettingsDialog = preloadable(() =>
  import("./drafting/DraftingSettingsDialog.tsx").then((m) => ({ default: m.DraftingSettingsDialog })),
);
const UnitsDialog = preloadable(() =>
  import("./units/UnitsDialog.tsx").then((m) => ({ default: m.UnitsDialog })),
);
const LayerManagerDialog = preloadable(() =>
  import("./layers/LayerManagerDialog.tsx").then((m) => ({ default: m.LayerManagerDialog })),
);
const LinetypeManagerDialog = preloadable(() =>
  import("./linetypes/LinetypeManagerDialog.tsx").then((m) => ({ default: m.LinetypeManagerDialog })),
);
const TextStyleDialog = preloadable(() =>
  import("./textstyle/TextStyleDialog.tsx").then((m) => ({ default: m.TextStyleDialog })),
);
const DimStyleDialog = preloadable(() =>
  import("./dimstyle/DimStyleDialog.tsx").then((m) => ({ default: m.DimStyleDialog })),
);
const PointStyleDialog = preloadable(() =>
  import("./pointstyle/PointStyleDialog.tsx").then((m) => ({ default: m.PointStyleDialog })),
);
const CurrentColorDialog = preloadable(() =>
  import("./pickers/CurrentPropertyDialogs.tsx").then((m) => ({ default: m.CurrentColorDialog })),
);
const CurrentLineweightDialog = preloadable(() =>
  import("./pickers/CurrentPropertyDialogs.tsx").then((m) => ({ default: m.CurrentLineweightDialog })),
);

const HatchDialog = preloadable(() =>
  import("./hatch/HatchDialog.tsx").then((m) => ({ default: m.HatchDialog })),
);
const InsertBlockDialog = preloadable(() =>
  import("./blocks/InsertBlockDialog.tsx").then((m) => ({ default: m.InsertBlockDialog })),
);
const AttributeManagerDialog = preloadable(() =>
  import("./blocks/AttributeManagerDialog.tsx").then((m) => ({ default: m.AttributeManagerDialog })),
);
const EditAttributesDialog = preloadable(() =>
  import("./blocks/EditAttributesDialog.tsx").then((m) => ({ default: m.EditAttributesDialog })),
);
const InsertTableDialog = preloadable(() =>
  import("./tables/InsertTableDialog.tsx").then((m) => ({ default: m.InsertTableDialog })),
);
const TableStyleDialog = preloadable(() =>
  import("./tables/TableStyleDialog.tsx").then((m) => ({ default: m.TableStyleDialog })),
);
const MLeaderStyleDialog = preloadable(() =>
  import("./mleaderstyle/MLeaderStyleDialog.tsx").then((m) => ({ default: m.MLeaderStyleDialog })),
);
const QuickSelectDialog = preloadable(() =>
  import("./qselect/QuickSelectDialog.tsx").then((m) => ({ default: m.QuickSelectDialog })),
);
const FindDialog = preloadable(() =>
  import("./find/FindDialog.tsx").then((m) => ({ default: m.FindDialog })),
);
const AliasesDialog = preloadable(() =>
  import("./aliases/AliasesDialog.tsx").then((m) => ({ default: m.AliasesDialog })),
);
const KeyboardShortcutsDialog = preloadable(() =>
  import("./shortcuts/KeyboardShortcutsDialog.tsx").then((m) => ({ default: m.KeyboardShortcutsDialog })),
);

const AboutDialog = preloadable(() =>
  import("./help/AboutDialog.tsx").then((m) => ({ default: m.AboutDialog })),
);
const ExportDialog = preloadable(() =>
  import("./export/ExportDialog.tsx").then((m) => ({ default: m.ExportDialog })),
);
const PlotDialog = preloadable(() =>
  import("./plot/PlotDialog.tsx").then((m) => ({ default: m.PlotDialog })),
);
const PageSetupDialog = preloadable(() =>
  import("./pagesetup/PageSetupDialog.tsx").then((m) => ({ default: m.PageSetupDialog })),
);
const PlotStylesDialog = preloadable(() =>
  import("./plotstyles/PlotStylesDialog.tsx").then((m) => ({ default: m.PlotStylesDialog })),
);
const ParametersDialog = preloadable(() =>
  import("./parameters/ParametersDialog.tsx").then((m) => ({ default: m.ParametersDialog })),
);
const ConstraintsDialog = preloadable(() =>
  import("./constraints/ConstraintsDialog.tsx").then((m) => ({ default: m.ConstraintsDialog })),
);
const QuickCalcDialog = preloadable(() =>
  import("./quickcalc/QuickCalcDialog.tsx").then((m) => ({ default: m.QuickCalcDialog })),
);
const XrefsDialog = preloadable(() =>
  import("./xrefs/XrefsDialog.tsx").then((m) => ({ default: m.XrefsDialog })),
);
const ViewsDialog = preloadable(() =>
  import("./views/ViewsDialog.tsx").then((m) => ({ default: m.ViewsDialog })),
);
const ViewportsDialog = preloadable(() =>
  import("./views/ViewportsDialog.tsx").then((m) => ({ default: m.ViewportsDialog })),
);
const FontsDialog = preloadable(() =>
  import("./fonts/FontsDialog.tsx").then((m) => ({ default: m.FontsDialog })),
);
const CommandReferenceDialog = preloadable(() =>
  import("./help/CommandReferenceDialog.tsx").then((m) => ({ default: m.CommandReferenceDialog })),
);
const Export3dDialog = preloadable(() =>
  import("./three/Export3dDialog.tsx").then((m) => ({ default: m.Export3dDialog })),
);
const Import3dDialog = preloadable(() =>
  import("./three/Import3dDialog.tsx").then((m) => ({ default: m.Import3dDialog })),
);
const SchedulesDialog = preloadable(() =>
  import("./three/SchedulesDialog.tsx").then((m) => ({ default: m.SchedulesDialog })),
);
const LevelsDialog = preloadable(() =>
  import("./three/LevelsDialog.tsx").then((m) => ({ default: m.LevelsDialog })),
);
const SceneDialog = preloadable(() =>
  import("./three/SceneDialog.tsx").then((m) => ({ default: m.SceneDialog })),
);

/** Every dialog, most used first (the order they load in idle time). */
const PRELOAD = [
  LayerManagerDialog,
  NewDrawingDialog,
  OptionsDialog,
  DraftingSettingsDialog,
  CurrentColorDialog,
  CurrentLineweightDialog,
  UnitsDialog,
  TextStyleDialog,
  DimStyleDialog,
  HatchDialog,
  InsertBlockDialog,
  LinetypeManagerDialog,
  PointStyleDialog,
  QuickSelectDialog,
  FindDialog,
  AttributeManagerDialog,
  EditAttributesDialog,
  InsertTableDialog,
  TableStyleDialog,
  MLeaderStyleDialog,
  AliasesDialog,
  KeyboardShortcutsDialog,
  AboutDialog,
  CommandReferenceDialog,
  ExportDialog,
  PlotDialog,
  PageSetupDialog,
  PlotStylesDialog,
  ParametersDialog,
  ConstraintsDialog,
  QuickCalcDialog,
  XrefsDialog,
  ViewsDialog,
  ViewportsDialog,
  FontsDialog,
  Export3dDialog,
  SchedulesDialog,
  LevelsDialog,
  Import3dDialog,
  SceneDialog,
];

/** Shows the dialog that menus, tools and context menus asked for (one at a time). */
export function DialogHost() {
  const request = useCurrentDialog();
  const { close, open } = useDialogs();
  // EXPORT, PLOT, PAGESETUP, PARAMETERS, CAL, XREF, VIEW, VPORTS... typed at `Command:` open their dialogs too.
  useExportTypedCommands();
  const engineReady = useEngineState((s) => s.status === "ready");
  useEffect(() => {
    if (!engineReady || !import.meta.env.PROD || !preloadAllowed()) return;
    return preloadWhenIdle(PRELOAD);
  }, [engineReady]);
  // Missing-font notices and dropped font files, whatever dialog is open.
  const watcher = <FontsWatcher onOpenManager={() => open({ kind: "fonts" })} />;
  // The window of a PDF being imported, and the report of the last one, live beside the dialogs.
  if (request === null)
    return (
      <>
        {watcher}
        <PdfHost />
      </>
    );
  const tab = request.tab;
  return (
    <>
      {watcher}
      <PdfHost />
      <ErrorBoundary>
        <Suspense fallback={null}>
          {request.kind === "export3d" ? <Export3dDialog.Component onClose={close} /> : null}
          {request.kind === "import3d" ? <Import3dDialog.Component onClose={close} /> : null}
          {request.kind === "schedules" ? <SchedulesDialog.Component onClose={close} /> : null}
          {request.kind === "levels" ? <LevelsDialog.Component onClose={close} /> : null}
          {request.kind === "sceneSettings" ? <SceneDialog.Component onClose={close} /> : null}
          {request.kind === "newDrawing" ? <NewDrawingDialog.Component onClose={close} /> : null}
          {request.kind === "options" ? <OptionsDialog.Component onClose={close} tab={tab} /> : null}
          {request.kind === "draftingSettings" ? (
            <DraftingSettingsDialog.Component onClose={close} tab={tab} />
          ) : null}
          {request.kind === "units" ? <UnitsDialog.Component onClose={close} /> : null}
          {request.kind === "layerManager" ? <LayerManagerDialog.Component onClose={close} /> : null}
          {request.kind === "linetypeManager" ? <LinetypeManagerDialog.Component onClose={close} /> : null}
          {request.kind === "textStyle" ? <TextStyleDialog.Component onClose={close} /> : null}
          {request.kind === "dimStyle" ? <DimStyleDialog.Component onClose={close} /> : null}
          {request.kind === "pointStyle" ? <PointStyleDialog.Component onClose={close} /> : null}
          {request.kind === "selectColor" ? <CurrentColorDialog.Component onClose={close} /> : null}
          {request.kind === "lineweight" ? <CurrentLineweightDialog.Component onClose={close} /> : null}
          {request.kind === "hatch" ? <HatchDialog.Component onClose={close} tab={tab} /> : null}
          {request.kind === "hatchEdit" ? <HatchDialog.Component onClose={close} mode="edit" /> : null}
          {request.kind === "insertBlock" ? (
            <InsertBlockDialog.Component onClose={close} name={request.block} />
          ) : null}
          {request.kind === "attributeManager" ? <AttributeManagerDialog.Component onClose={close} /> : null}
          {request.kind === "editAttributes" ? <EditAttributesDialog.Component onClose={close} /> : null}
          {request.kind === "insertTable" ? <InsertTableDialog.Component onClose={close} /> : null}
          {request.kind === "tableStyle" ? <TableStyleDialog.Component onClose={close} /> : null}
          {request.kind === "mleaderStyle" ? <MLeaderStyleDialog.Component onClose={close} /> : null}
          {request.kind === "quickSelect" ? <QuickSelectDialog.Component onClose={close} /> : null}
          {request.kind === "find" ? <FindDialog.Component onClose={close} /> : null}
          {request.kind === "aliases" ? <AliasesDialog.Component onClose={close} /> : null}
          {request.kind === "shortcuts" ? <KeyboardShortcutsDialog.Component onClose={close} /> : null}
          {request.kind === "about" ? <AboutDialog.Component onClose={close} /> : null}
          {request.kind === "commandReference" ? <CommandReferenceDialog.Component onClose={close} /> : null}
          {request.kind === "export" ? <ExportDialog.Component onClose={close} tab={tab} /> : null}
          {request.kind === "plot" ? <PlotDialog.Component onClose={close} tab={tab} /> : null}
          {request.kind === "pageSetup" ? <PageSetupDialog.Component onClose={close} layout={tab} /> : null}
          {request.kind === "plotStyles" ? <PlotStylesDialog.Component onClose={close} table={tab} /> : null}
          {request.kind === "parameters" ? <ParametersDialog.Component onClose={close} /> : null}
          {request.kind === "constraints" ? <ConstraintsDialog.Component onClose={close} tab={tab} /> : null}
          {request.kind === "quickCalc" ? <QuickCalcDialog.Component onClose={close} /> : null}
          {request.kind === "xrefs" ? <XrefsDialog.Component onClose={close} tab={tab} /> : null}
          {request.kind === "views" ? <ViewsDialog.Component onClose={close} /> : null}
          {request.kind === "viewports" ? <ViewportsDialog.Component onClose={close} tab={tab} /> : null}
          {request.kind === "fonts" ? <FontsDialog.Component onClose={close} tab={tab} /> : null}
        </Suspense>
      </ErrorBoundary>
    </>
  );
}
