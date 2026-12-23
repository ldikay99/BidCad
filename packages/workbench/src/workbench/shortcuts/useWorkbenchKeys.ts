import type { KeyboardEvent } from "react";
import {
  type EngineSession,
  type FileActions,
  useEngineSession,
  useFileActions,
} from "../../engine/index.ts";
import { type UiStore, useUiStore } from "../../state/ui.ts";
import { type DialogsApi, runCommandOrDialog, useDialogs } from "../dialogs/index.ts";
import { leaveOnlyDrawing, toggleOnlyDrawing } from "../shell/onlyDrawing.ts";
import { isPrintable, resolveShortcut, type ShortcutAction } from "./keymap.ts";
import { toggleModeFromKey } from "./modeFeedback.ts";
import { shortcutStoreOf } from "./store.ts";

/** The command line input carries this attribute; the focus model treats it apart from other fields. */
export const COMMAND_LINE_ATTRIBUTE = "data-bc-command-line";
/** Dynamic input fields carry this one: shortcuts work there as in the command line. */
export const DYNAMIC_INPUT_ATTRIBUTE = "data-bc-dynamic-input";

/** Menus, dialogs and lists handle their own keys. */
const OWN_KEYS = '[role="dialog"], [role="alertdialog"], [role="menu"], [role="menubar"], [role="listbox"]';
const EDITABLE = 'input, textarea, select, [contenteditable=""], [contenteditable="true"]';
/** Elements whose Space and Enter mean "activate me". */
const ACTIVATES =
  'button, a[href], summary, [role="button"], [role="tab"], [role="menuitem"], [role="option"], [role="checkbox"], [role="switch"], [role="link"]';

export function runShortcut(
  action: ShortcutAction,
  session: EngineSession,
  files: FileActions,
  dialogs: DialogsApi,
  ui: UiStore,
): void {
  switch (action.kind) {
    case "mode":
      void toggleModeFromKey(session, action.mode);
      return;
    case "history":
      session.store.setState((s) => ({ historyExpanded: !s.historyExpanded }));
      return;
    case "file":
      if (action.action === "new") void files.newDrawing();
      else if (action.action === "open") void files.open();
      else if (action.action === "save") void files.save();
      else files.requestSaveAs();
      return;
    case "command":
      runCommandOrDialog(session, dialogs, action.id, action.interactive, { fromKey: true });
      return;
    case "cycle":
      void session.cycleUnderCursor();
      return;
    case "onlyDrawing":
      toggleOnlyDrawing(ui);
      return;
  }
}

/**
 * The workbench's keyboard model, as a `keydown` handler for its root element:
 * - function keys and chords run their shortcut from the keymap (built-in, registry and the person's
 *   customizations): F3 F7–F12 modes, F2 history, Ctrl+Z, Ctrl+S, Delete, Shift+Space…;
 * - printable keys pressed anywhere but in a text field go to dynamic input while it shows fields
 *   beside the cursor, else to the command line (and focus it);
 * - Space and Enter on the canvas (or any non-activating element) submit the command line: Enter at
 *   `Command:` repeats the last command;
 * - Esc cancels the running command; at `Command:` it clears the selection (and brings the panels back
 *   when only the drawing shows).
 * Menus and dialogs (also when portalled) keep their own keys.
 */
export function useWorkbenchKeys(): (event: KeyboardEvent<HTMLElement>) => void {
  const session = useEngineSession();
  const files = useFileActions();
  const dialogs = useDialogs();
  const ui = useUiStore();
  return (event) => {
    if (event.defaultPrevented || event.nativeEvent.isComposing) return;
    const target = event.target instanceof Element ? event.target : null;
    if (target === null || target.closest(OWN_KEYS) !== null) return;
    const inCommandLine = target.hasAttribute(COMMAND_LINE_ATTRIBUTE);
    const inDynamicInput = target.hasAttribute(DYNAMIC_INPUT_ATTRIBUTE);
    if (!inCommandLine && !inDynamicInput && target.closest(EDITABLE) !== null) return;
    const commandLine = session.commandLine;
    const textField = inDynamicInput
      ? { empty: !(target instanceof HTMLInputElement && target.value !== "") }
      : inCommandLine
        ? { empty: !(commandLine?.hasText() ?? false) }
        : null;
    const overrides = shortcutStoreOf(session).getState().overrides;
    const action = resolveShortcut(event, session.store.getState().commands, textField, overrides);
    if (action !== null) {
      event.preventDefault();
      runShortcut(action, session, files, dialogs, ui);
      return;
    }
    // The command line and dynamic input handle typing, Space, Enter and Esc themselves.
    if (inCommandLine || inDynamicInput) return;
    if (isPrintable(event) && event.key !== " ") {
      event.preventDefault();
      const dynamic = session.dynamicInput;
      if (dynamic !== null) dynamic.type(event.key);
      else commandLine?.type(event.key);
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      leaveOnlyDrawing(session, ui);
      void session.escape();
      return;
    }
    if ((event.key === "Enter" || event.key === " ") && target.closest(ACTIVATES) === null) {
      event.preventDefault();
      if (commandLine) commandLine.submit();
      else void session.submit("");
    }
  };
}
