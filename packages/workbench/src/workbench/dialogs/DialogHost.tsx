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
      </Suspense>
    </ErrorBoundary>
  );
}
