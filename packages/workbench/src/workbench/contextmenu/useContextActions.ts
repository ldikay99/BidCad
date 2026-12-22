import {
  type EngineSession,
  type FileActions,
  useEngineSession,
  useFileActions,
} from "../../engine/index.ts";
import { useDialogs } from "../dialogs/index.ts";
import { useRunAction } from "../menus/useRunAction.ts";
import { visibilityPlan } from "../palettes/layers/switches.ts";
import { shownSplit, showSplit } from "../three/split.ts";
import type { ContextAction } from "./model.ts";

export interface ContextActionHooks {
  /** Asks for a new name for a layout (the rename dialog). */
  renameLayout: (name: string) => void;
  /** Moves the keyboard focus into the Properties palette. */
  focusProperties: () => void;
}

/** A drawing's tab was chosen: its actions work on that drawing, so it becomes the active one first. */
async function runOnDoc(
  session: EngineSession,
  files: FileActions,
  op: "save" | "saveAs" | "close",
  index: number,
): Promise<void> {
  if (op === "close") {
    files.requestClose(index);
    return;
  }
  if (session.store.getState().activeDoc !== index) {
    await session.call("doc.activate", { index }).catch(() => undefined);
  }
  if (op === "save") await files.save();
  else files.requestSaveAs(index);
}

/**
 * Close All and Close Others: drawings without changes close at once, one after the other (by their
 * stable id, since positions can move); the first one with unsaved changes asks, as closing its tab does.
 */
async function closeDocs(
  session: EngineSession,
  files: FileActions,
  op: "closeAll" | "closeOthers",
  index: number,
): Promise<void> {
  const docs = session.store.getState().docs;
  const keep = op === "closeOthers" ? docs.find((d) => d.index === index)?.uid : undefined;
  const clean = docs.filter((d) => d.uid !== keep && !d.dirty).map((d) => d.uid);
  for (const uid of clean) {
    const doc = session.store.getState().docs.find((d) => d.uid === uid);
    if (doc !== undefined) await files.close(doc.index);
  }
  const dirty = session.store.getState().docs.find((d) => d.uid !== keep && d.dirty);
  if (dirty !== undefined) files.requestClose(dirty.index);
}

/**
 * What choosing a shortcut menu item does: a registry command, one of the workbench's file actions, or
 * a plain input to the running command. Never CAD logic: the engine does the work and answers with a delta.
 */
export function useContextActions(hooks: ContextActionHooks): (action: ContextAction) => void {
  const session = useEngineSession();
  const files = useFileActions();
  const dialogs = useDialogs();
  const runMenuAction = useRunAction();
  return (action) => {
    switch (action.type) {
      case "command":
        runMenuAction({ type: "command", id: action.id, interactive: action.interactive });
        return;
      case "dialog":
        dialogs.open(action.request);
        return;
      case "enter":
        void session.submit("");
        return;
      case "cancel":
        void session.escape();
        return;
      case "keyword":
        void session.answerKeyword(action.keyword);
        return;
      case "snap":
        // The override word is typed at the point prompt (`_endpoint`), not recorded as typed history.
        void session.send("cmd.line", { text: action.word });
        return;
      case "type":
        void session.submit(action.text);
        return;
      case "deselect":
        void session.send("selection.set", { handles: [] });
        return;
      case "showIn":
        if (action.half === "model") void session.executeCommand("view3d.fit", { selection: true });
        else {
          const handles = [...session.store.getState().selection];
          void session.executeCommand("zoom", { mode: "object", handles });
        }
        return;
      case "swapSides":
        void showSplit(session, { swap: shownSplit(session.store.getState())?.swap !== true });
        return;
      case "focusProperties":
        hooks.focusProperties();
        return;
      case "copyHistory": {
        const text = session.store
          .getState()
          .history.map((line) => line.text)
          .join("\n");
        void navigator.clipboard?.writeText(text).catch(() => undefined);
        return;
      }
      case "file":
        if (action.action === "open") void files.open();
        else void files.newDrawing();
        return;
      case "doc":
        void runOnDoc(session, files, action.op, action.index);
        return;
      case "docs":
        void closeDocs(session, files, action.op, action.index);
        return;
      case "layout":
        if (action.op === "new") void session.executeCommand("layout.new", {});
        else if (action.name !== null && action.op === "rename") hooks.renameLayout(action.name);
        else if (action.name !== null) void session.executeCommand("layout.delete", { name: action.name });
        return;
      case "layer":
        if (action.op === "new") void session.executeCommand("layer.new", { name: action.name });
        else if (action.op === "delete") void session.executeCommand("layer.delete", { name: action.name });
        else void session.executeCommand("layer.current", { name: action.name });
        return;
      case "showAllLayers": {
        const set = visibilityPlan(session.store.getState().layers, () => true);
        if (set.length > 0) void session.executeCommand("layer.apply", { set });
        return;
      }
    }
  };
}
