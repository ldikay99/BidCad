import { lazy, Suspense } from "react";
import { ErrorBoundary } from "../ErrorBoundary.tsx";
import { useCurrentDialog, useDialogs } from "./DialogsProvider.tsx";

/*
 * Every dialog is its own chunk: it loads when it is first opened, never with the workbench shell.
 */
const OptionsDialog = lazy(() =>
  import("./options/OptionsDialog.tsx").then((m) => ({ default: m.OptionsDialog })),
);
const DraftingSettingsDialog = lazy(() =>
  import("./drafting/DraftingSettingsDialog.tsx").then((m) => ({ default: m.DraftingSettingsDialog })),
);
const UnitsDialog = lazy(() => import("./units/UnitsDialog.tsx").then((m) => ({ default: m.UnitsDialog })));
const LayerManagerDialog = lazy(() =>
  import("./layers/LayerManagerDialog.tsx").then((m) => ({ default: m.LayerManagerDialog })),
);
const LinetypeManagerDialog = lazy(() =>
  import("./linetypes/LinetypeManagerDialog.tsx").then((m) => ({ default: m.LinetypeManagerDialog })),
);
const TextStyleDialog = lazy(() =>
  import("./textstyle/TextStyleDialog.tsx").then((m) => ({ default: m.TextStyleDialog })),
);
const DimStyleDialog = lazy(() =>
  import("./dimstyle/DimStyleDialog.tsx").then((m) => ({ default: m.DimStyleDialog })),
);
const PointStyleDialog = lazy(() =>
  import("./pointstyle/PointStyleDialog.tsx").then((m) => ({ default: m.PointStyleDialog })),
);
const CurrentColorDialog = lazy(() =>
  import("./pickers/CurrentPropertyDialogs.tsx").then((m) => ({ default: m.CurrentColorDialog })),
);
const CurrentLineweightDialog = lazy(() =>
  import("./pickers/CurrentPropertyDialogs.tsx").then((m) => ({ default: m.CurrentLineweightDialog })),
);

const HatchDialog = lazy(() => import("./hatch/HatchDialog.tsx").then((m) => ({ default: m.HatchDialog })));
const InsertBlockDialog = lazy(() =>
  import("./blocks/InsertBlockDialog.tsx").then((m) => ({ default: m.InsertBlockDialog })),
);
const AttributeManagerDialog = lazy(() =>
  import("./blocks/AttributeManagerDialog.tsx").then((m) => ({ default: m.AttributeManagerDialog })),
);
const EditAttributesDialog = lazy(() =>
  import("./blocks/EditAttributesDialog.tsx").then((m) => ({ default: m.EditAttributesDialog })),
);
const InsertTableDialog = lazy(() =>
  import("./tables/InsertTableDialog.tsx").then((m) => ({ default: m.InsertTableDialog })),
);
const TableStyleDialog = lazy(() =>
  import("./tables/TableStyleDialog.tsx").then((m) => ({ default: m.TableStyleDialog })),
);
const MLeaderStyleDialog = lazy(() =>
  import("./mleaderstyle/MLeaderStyleDialog.tsx").then((m) => ({ default: m.MLeaderStyleDialog })),
);
const QuickSelectDialog = lazy(() =>
  import("./qselect/QuickSelectDialog.tsx").then((m) => ({ default: m.QuickSelectDialog })),
);
const FindDialog = lazy(() => import("./find/FindDialog.tsx").then((m) => ({ default: m.FindDialog })));
const AliasesDialog = lazy(() =>
  import("./aliases/AliasesDialog.tsx").then((m) => ({ default: m.AliasesDialog })),
);
const KeyboardShortcutsDialog = lazy(() =>
  import("./shortcuts/KeyboardShortcutsDialog.tsx").then((m) => ({ default: m.KeyboardShortcutsDialog })),
);

const AboutDialog = lazy(() => import("./help/AboutDialog.tsx").then((m) => ({ default: m.AboutDialog })));
const CommandReferenceDialog = lazy(() =>
  import("./help/CommandReferenceDialog.tsx").then((m) => ({ default: m.CommandReferenceDialog })),
);

/** Shows the dialog that menus, tools and context menus asked for (one at a time). */
export function DialogHost() {
  const request = useCurrentDialog();
  const { close } = useDialogs();
  if (request === null) return null;
  const tab = request.tab;
  return (
    <ErrorBoundary>
      <Suspense fallback={null}>
        {request.kind === "options" ? <OptionsDialog onClose={close} tab={tab} /> : null}
        {request.kind === "draftingSettings" ? <DraftingSettingsDialog onClose={close} tab={tab} /> : null}
        {request.kind === "units" ? <UnitsDialog onClose={close} /> : null}
        {request.kind === "layerManager" ? <LayerManagerDialog onClose={close} /> : null}
        {request.kind === "linetypeManager" ? <LinetypeManagerDialog onClose={close} /> : null}
        {request.kind === "textStyle" ? <TextStyleDialog onClose={close} /> : null}
        {request.kind === "dimStyle" ? <DimStyleDialog onClose={close} /> : null}
        {request.kind === "pointStyle" ? <PointStyleDialog onClose={close} /> : null}
        {request.kind === "selectColor" ? <CurrentColorDialog onClose={close} /> : null}
        {request.kind === "lineweight" ? <CurrentLineweightDialog onClose={close} /> : null}
        {request.kind === "hatch" ? <HatchDialog onClose={close} tab={tab} /> : null}
        {request.kind === "hatchEdit" ? <HatchDialog onClose={close} mode="edit" /> : null}
        {request.kind === "insertBlock" ? <InsertBlockDialog onClose={close} name={request.block} /> : null}
        {request.kind === "attributeManager" ? <AttributeManagerDialog onClose={close} /> : null}
        {request.kind === "editAttributes" ? <EditAttributesDialog onClose={close} /> : null}
        {request.kind === "insertTable" ? <InsertTableDialog onClose={close} /> : null}
        {request.kind === "tableStyle" ? <TableStyleDialog onClose={close} /> : null}
        {request.kind === "mleaderStyle" ? <MLeaderStyleDialog onClose={close} /> : null}
        {request.kind === "quickSelect" ? <QuickSelectDialog onClose={close} /> : null}
        {request.kind === "find" ? <FindDialog onClose={close} /> : null}
        {request.kind === "aliases" ? <AliasesDialog onClose={close} /> : null}
        {request.kind === "shortcuts" ? <KeyboardShortcutsDialog onClose={close} /> : null}
        {request.kind === "about" ? <AboutDialog onClose={close} /> : null}
        {request.kind === "commandReference" ? <CommandReferenceDialog onClose={close} /> : null}
      </Suspense>
    </ErrorBoundary>
  );
}
