import type { Loading, StartupPhase } from "@bidcad/engine-client";
import type {
  CommandInfo,
  CyclingList,
  DocSummary,
  DraftingSettings,
  LayerInfo,
  LayoutInfo,
  Prompt,
  StateDelta,
  View3dInfo,
} from "@bidcad/protocol";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { OpenFailure } from "./fileErrors.ts";

/** The command history keeps at most this many lines (as the engine does). */
export const HISTORY_LIMIT = 5000;
/** Previous inputs Up/Down can recall. */
export const RECALL_LIMIT = 200;
/** How long an information notice stays. */
export const INFO_NOTICE_MS = 6000;

export type EngineStatus = "starting" | "ready" | "recovering" | "failed";

/**
 * One line of the command history. `engine` lines come from `StateDelta.logAppend` (the engine writes
 * each answered prompt there itself, with what was typed); `error` lines are requests the engine
 * refused.
 */
export interface HistoryLine {
  id: number;
  text: string;
  kind: "engine" | "error";
}

/** What a notice says; the text is looked up (and translated) when it is shown. */
export type NoticeCode =
  | "dwgNeedsServer"
  | "unsupportedFile"
  | "openFailed"
  | "saveFailed"
  | "saved"
  | "hostLoadFailed"
  | "engineRestarted"
  | "engineRestartedSkipped"
  | "fileWarnings"
  | "recentChooseAgain"
  | "recentDenied"
  | "recentMissing";

/** A short message for the person. */
export interface Notice {
  id: number;
  code: NoticeCode;
  /** Untranslated detail (a file name or an engine message), shown with the message. */
  detail?: string;
  /** Why a file could not be opened (`openFailed`): picks the sentence and what the person can do. */
  reason?: OpenFailure;
  /** The engine's own words, behind the notice's "Details" disclosure and never in the message itself. */
  technical?: string;
  tone: "info" | "error";
}

export type WorkbenchDialog =
  | { kind: "saveAs"; index: number; closeAfter: boolean }
  | { kind: "close"; index: number }
  | null;

export interface EngineState {
  status: EngineStatus;
  /** How far the engine's startup got (`starting`, `recovering`): the canvas shows it. */
  startupPhase: StartupPhase;
  /** Why the engine is not running (`failed`). */
  failure: string | null;
  revision: number;
  /** The prompt line as the engine formats it ("Command:", "LINE Specify first point:"). */
  promptText: string;
  /** The running command's structured prompt (keywords, default, what it accepts). */
  prompt: Prompt | null;
  /** Bumps with every prompt the engine shows (a new prompt resets what was typed beside the cursor). */
  promptSerial: number;
  /** The running command (upper case as the engine names it), `null` when idle. */
  running: string | null;
  history: readonly HistoryLine[];
  /** Inputs typed at the command line, oldest first, for Up/Down recall. */
  recall: readonly string[];
  selection: readonly string[];
  docs: readonly DocSummary[];
  activeDoc: number | null;
  drafting: DraftingSettings | null;
  commands: readonly CommandInfo[];
  layouts: readonly LayoutInfo[];
  /** The active drawing's layers (`query.tables`), in table order. */
  layers: readonly LayerInfo[];
  /** The layer new objects go on. */
  currentLayer: string;
  /** Names of the loaded linetypes. */
  linetypes: readonly string[];
  /** Bumps whenever the tables were fetched again (palettes drop their inline edits). */
  tablesEpoch: number;
  /** A journal from a previous page waits for Restore or Discard. */
  previousJournal: boolean;
  /** Bumps when the engine needs a new `<canvas>` (after a crash). */
  canvasEpoch: number;
  notices: readonly Notice[];
  dialog: WorkbenchDialog;
  historyExpanded: boolean;
  /** Overlapping objects to choose from (selection cycling), shown as a list beside the click. */
  cycling: CyclingList | null;
  /** The 3D view of the active drawing (`null` until it was shown once). */
  view3d: View3dInfo | null;
  /** What the engine is busy with, as it says (a file, the 3D view): the canvas shows it. */
  loading: Loading | null;
  /** Something asked for that the engine has not begun: a file still being read from the disk. */
  waiting: Loading | null;
}

export const INITIAL_ENGINE_STATE: EngineState = {
  status: "starting",
  startupPhase: "worker",
  failure: null,
  revision: 0,
  promptText: "Command:",
  prompt: null,
  promptSerial: 0,
  running: null,
  history: [],
  recall: [],
  selection: [],
  docs: [],
  activeDoc: null,
  drafting: null,
  commands: [],
  layouts: [],
  layers: [],
  currentLayer: "0",
  linetypes: [],
  tablesEpoch: 0,
  previousJournal: false,
  canvasEpoch: 0,
  notices: [],
  dialog: null,
  historyExpanded: false,
  cycling: null,
  view3d: null,
  loading: null,
  waiting: null,
};

export type EngineStore = StoreApi<EngineState>;

let nextId = 1;
const lineId = () => nextId++;

function appendLines(
  history: readonly HistoryLine[],
  lines: readonly Omit<HistoryLine, "id">[],
): readonly HistoryLine[] {
  if (lines.length === 0) return history;
  const next = [...history, ...lines.map((l) => ({ ...l, id: lineId() }))];
  return next.length > HISTORY_LIMIT ? next.slice(next.length - HISTORY_LIMIT) : next;
}

/**
 * The mirror's reducer: what the state becomes after `delta`. Absent fields are unchanged; arrays are
 * replaced only when the delta carries them, so selectors over untouched fields stay quiet. A delta older
 * than the mirror (a lower revision) only contributes its history lines.
 */
export function reduceDelta(s: EngineState, d: StateDelta): Partial<EngineState> {
  const stale = d.revision < s.revision;
  const lines: Omit<HistoryLine, "id">[] = [];
  const out: Partial<EngineState> = {};
  if (!stale) {
    out.revision = d.revision;
    if (d.prompt !== undefined) {
      // Answered prompts reach the history through `logAppend`: the engine echoes each one.
      out.promptText = d.prompt.text;
      out.promptSerial = s.promptSerial + 1;
      out.prompt = d.prompt.active;
    }
    if (d.running !== undefined) out.running = d.running;
    if (d.selection !== undefined) out.selection = d.selection;
    if (d.docs !== undefined) out.docs = d.docs;
    if (d.activeDoc !== undefined) out.activeDoc = d.activeDoc;
    if (d.cycling !== undefined) out.cycling = d.cycling;
    if (d.view3d !== undefined) out.view3d = d.view3d;
  }
  for (const text of d.logAppend) lines.push({ text, kind: "engine" });
  for (const e of d.errors) {
    if (!d.logAppend.includes(e.message)) lines.push({ text: e.message, kind: "error" });
  }
  const history = appendLines(s.history, lines);
  if (history !== s.history) out.history = history;
  return out;
}

export function createEngineStore(initial: Partial<EngineState> = {}): EngineStore {
  return createStore<EngineState>()(() => ({ ...INITIAL_ENGINE_STATE, ...initial }));
}

export function applyDelta(store: EngineStore, d: StateDelta): void {
  const patch = reduceDelta(store.getState(), d);
  if (Object.keys(patch).length > 0) store.setState(patch);
}

/** Writes lines to the command history (typed answers, refused requests). */
export function pushHistory(store: EngineStore, lines: readonly Omit<HistoryLine, "id">[]): void {
  const s = store.getState();
  const history = appendLines(s.history, lines);
  if (history !== s.history) store.setState({ history });
}

/** Remembers a typed input for Up/Down recall (consecutive duplicates collapse). */
export function remember(store: EngineStore, text: string): void {
  const value = text.trim();
  if (value === "") return;
  const { recall } = store.getState();
  if (recall[recall.length - 1] === value) return;
  const next = [...recall, value];
  store.setState({ recall: next.length > RECALL_LIMIT ? next.slice(next.length - RECALL_LIMIT) : next });
}

export function addNotice(store: EngineStore, notice: Omit<Notice, "id">): number {
  const id = lineId();
  store.setState((s) => ({ notices: [...s.notices.slice(-4), { ...notice, id }] }));
  // Information goes away by itself; errors stay until dismissed.
  if (notice.tone === "info") setTimeout(() => dismissNotice(store, id), INFO_NOTICE_MS);
  return id;
}

export function dismissNotice(store: EngineStore, id: number): void {
  store.setState((s) => ({ notices: s.notices.filter((n) => n.id !== id) }));
}

/** Commands that can move the current-layer marker without changing the layer table itself. */
const LAYER_COMMAND = /^(-?lay|layer|clayer|setvar$|undo$|redo$|u$)/i;

/**
 * A delta that can have changed what `query.tables` answers. Making a layer current leaves the layer
 * table equal, so the commands that only move the marker count too.
 */
export function needsTables(d: StateDelta): boolean {
  const t = d.tablesChanged;
  if (t !== undefined && (t.layers || t.styles || t.layouts)) return true;
  return d.committed.some((c) => LAYER_COMMAND.test(c.kind === "execute" ? c.id : c.name));
}

/** The active document's summary, if any. */
export function activeDocument(s: Pick<EngineState, "docs" | "activeDoc">): DocSummary | null {
  if (s.activeDoc === null) return null;
  return s.docs.find((d) => d.index === s.activeDoc) ?? null;
}

/** The prompt asks for free text: spaces are typed, not answers. */
export function takesFreeText(prompt: Prompt | null): boolean {
  return prompt?.accept.text === true && !prompt.accept.point && !prompt.accept.number;
}
