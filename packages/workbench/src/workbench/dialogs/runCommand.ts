import type { EngineSession } from "../../engine/index.ts";
import { choosePdf } from "../pdf/open.ts";
import { is3d, show3d } from "../three/actions.ts";
import { panelFor } from "../three/panels.ts";
import { showSplit, wantsSplit } from "../three/split.ts";
import { buildingOf } from "../three/storeys/building.ts";
import { readVar } from "./common/vars.ts";
import type { DialogsApi } from "./DialogsProvider.tsx";
import { dialogFor } from "./model.ts";

/** How a command was asked for. */
export interface RunOptions {
  /**
   * A keyboard shortcut: a command without prompts runs its JSON form silently (Delete with nothing
   * selected says nothing), as the desktop convention does for its keys.
   */
  readonly fromKey?: boolean;
}

/** Where the file the person chose goes before its path answers the prompt. */
const IMPORT_DIR = "imports";
/** The commands whose first prompt asks for a file, and what the browser's file chooser offers for them. */
const ASKS_FILE: Readonly<Record<string, string>> = {
  import: ".dxf,.dwg",
  "picture.add": "image/png,image/jpeg,image/webp",
};

/**
 * Starts a command the way a person asking for it by name expects: the commands whose desktop form is a
 * dialog (Options, Units, Layer Properties Manager, Command Reference, …) open that dialog, whose OK sends
 * the command's JSON form; everything else starts in the engine as if typed (`cmd.start`: it prompts for
 * what it needs and reports what it did on the command line; a running command is cancelled first).
 * Shortcut keys run a prompt-less command's JSON form instead, and an interactive command they toggle at
 * once (F5) too. Hatch and Gradient honour HPDLGMODE: 0 keeps them on the command line. IMPORT and
 * Add Picture also offer the browser's file chooser. Menus, tools, shortcuts and the Command Reference all start commands here.
 */
export function runCommandOrDialog(
  session: EngineSession,
  dialogs: DialogsApi,
  id: string,
  interactive: boolean,
  options: RunOptions = {},
): void {
  // The 3D view is a switch, not a prompt, and the component and material commands open their palettes.
  if (id === "view3d") {
    void show3d(session, !is3d(session.store.getState()));
    return;
  }
  if (id === "view3d.split") {
    void showSplit(session, { on: !wantsSplit(session.store.getState()) });
    return;
  }
  // The sheets of a PDF are looked at and chosen in their own window; the command takes what was chosen.
  if (id === "pdf.import") {
    choosePdf(session);
    return;
  }
  const panel = panelFor(id);
  if (panel !== undefined) {
    if (panel === "storeys") {
      buildingOf(session).setState({ tab: id === "model3d.check" ? "checks" : "storeys" });
    }
    session.three.setState({ panel });
    return;
  }
  const dialog = dialogFor(id);
  if (dialog === undefined) {
    void session.shortcutCommand(id, startsAsTyped(session, id, interactive, options));
    if (Object.hasOwn(ASKS_FILE, id) && !(options.fromKey ?? false)) chooseFile(session, id);
  } else if (dialog.kind === "hatch") {
    void readVar(session, "HPDLGMODE").then((mode) => {
      if (mode === 0 || mode === false) void session.shortcutCommand(id, interactive);
      else dialogs.open(dialog);
    });
  } else {
    dialogs.open(dialog);
  }
}

/**
 * Whether the command starts as if typed (`cmd.start`) rather than running its JSON form: interactive
 * commands start unless the caller toggles them at once (function keys); a command with no prompts of its
 * own starts too (the engine then reports its answer on the command line, and asks for the parameters
 * its JSON form needs), except from a shortcut key.
 */
export function startsAsTyped(
  session: EngineSession,
  id: string,
  interactive: boolean,
  options: RunOptions = {},
): boolean {
  if (interactive) return true;
  if (options.fromKey ?? false) return false;
  const info = session.store.getState().commands.find((c) => c.id === id);
  return info === undefined || !info.interactive;
}

/**
 * The prompt asks for a file name; in the browser the file comes from the file chooser instead: the
 * chosen file is mounted in the engine's file system and its path answers the prompt (so it is the
 * engine's one command and one undo step). Dismissing the chooser leaves the prompt for a typed path or Esc.
 */
function chooseFile(session: EngineSession, id: string): void {
  if (typeof document === "undefined") return;
  const input = document.createElement("input");
  input.type = "file";
  input.accept = ASKS_FILE[id] ?? "";
  input.style.display = "none";
  input.addEventListener(
    "change",
    () => {
      const file = input.files?.[0];
      input.remove();
      if (file !== undefined) void giveFile(session, id, file);
    },
    { once: true },
  );
  input.addEventListener("cancel", () => input.remove(), { once: true });
  document.body.append(input);
  input.click();
}

async function giveFile(session: EngineSession, id: string, file: File): Promise<void> {
  const engine = session.engine;
  if (engine === null) return;
  const safe = file.name.replace(/[^\w.\- ]+/g, "_").slice(-128) || "file";
  const path = `${IMPORT_DIR}/${safe}`;
  try {
    await engine.vfsPut(path, await file.arrayBuffer());
  } catch {
    return;
  }
  // Still at the prompt: the path answers it (the person may have typed one meanwhile).
  if (session.store.getState().running?.toUpperCase() === id.toUpperCase()) await session.submit(path);
}
