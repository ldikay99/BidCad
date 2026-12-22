import { useI18n } from "../../i18n/index.ts";
import { useSnapModeLabels } from "../snap/modes.ts";
import type { ItemLabel, LabelId } from "./model.ts";

/** The words of the shortcut menus (every one a literal `t()` call, so the catalogs can find it). */
export function useContextLabels(): (label: ItemLabel) => string {
  const { t } = useI18n();
  const snap = useSnapModeLabels();
  const words: Readonly<Record<LabelId, string>> = {
    repeat: t("Repeat last command"),
    recentInput: t("Recent input"),
    clipboard: t("Clipboard"),
    cut: t("Cut"),
    copy: t("Copy"),
    paste: t("Paste"),
    pasteBlock: t("Paste as block"),
    pasteOriginal: t("Paste to original coordinates"),
    copyBase: t("Copy with base point"),
    isolate: t("Isolate"),
    isolateObjects: t("Isolate objects"),
    hideObjects: t("Hide objects"),
    endIsolation: t("End object isolation"),
    undo: t("Undo"),
    redo: t("Redo"),
    pan: t("Pan"),
    zoom: t("Zoom"),
    quickSelect: t("Quick Select…"),
    find: t("Find…"),
    options: t("Options…"),
    erase: t("Erase"),
    move: t("Move"),
    copySelection: t("Copy selection"),
    scale: t("Scale"),
    rotate: t("Rotate"),
    drawOrder: t("Draw order"),
    bringToFront: t("Bring to front"),
    sendToBack: t("Send to back"),
    bringAbove: t("Bring above objects"),
    sendUnder: t("Send under objects"),
    deselectAll: t("Deselect all"),
    properties: t("Properties"),
    quickProperties: t("Quick properties"),
    enter: t("Enter"),
    cancel: t("Cancel"),
    snapOverrides: t("Snap overrides"),
    snapNone: t("None"),
    recentCommands: t("Recent commands"),
    copyHistory: t("Copy history"),
    newDrawing: t("New"),
    open: t("Open…"),
    save: t("Save"),
    saveAs: t("Save As…"),
    close: t("Close"),
    closeAll: t("Close all"),
    closeOthers: t("Close others"),
    newLayout: t("New layout"),
    renameLayout: t("Rename layout"),
    deleteLayout: t("Delete layout"),
    pageSetup: t("Page setup…"),
    newLayer: t("New layer"),
    deleteLayer: t("Delete layer"),
    setCurrent: t("Set current"),
    isolateLayer: t("Isolate layer"),
    endLayerIsolation: t("End layer isolation"),
    layerManager: t("Layer properties manager…"),
    turnAllLayersOn: t("Turn all layers on"),
    layers: t("Layers"),
    hideLayers: t("Hide its layers"),
    onlyLayers: t("Only its layers"),
    showAllLayers: t("Show all layers"),
    showIn3d: t("Show in the 3D view"),
    showInPlan: t("Show in the plan"),
    swapSides: t("Swap the plan and the 3D view"),
    none: t("None"),
  };
  return (label) => {
    if ("id" in label) return words[label.id];
    if ("snapMode" in label) return snap[label.snapMode] ?? label.snapMode;
    return label.text;
  };
}
