import type {
  CommandInfo,
  DocSummary,
  DraftingSettings,
  LayerInfo,
  LayoutInfo,
  Prompt,
  StateDelta,
} from "@bidcad/protocol";
import { createStore, type StoreApi } from "zustand/vanilla";

/** The command history keeps at most this many lines (as the engine does). */
export const HISTORY_LIMIT = 5000;
/** Previous inputs Up/Down can recall. */
export const RECALL_LIMIT = 200;
/** How long an information notice stays. */
export const INFO_NOTICE_MS = 6000;

export type EngineStatus = "starting" | "ready" | "recovering" | "failed";

/**
 * One line of the command history. `engine` lines come from `StateDelta.logAppend`; `echo` lines are
 * answered prompts (the prompt and what was typed); `error` lines are requests the engine refused.
 */
export interface HistoryLine {
  id: number;
  text: string;
  kind: "engine" | "echo" | "error";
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
  | "fileWarnings";

/** A short message for the person. */
export interface Notice {
  id: number;
  code: NoticeCode;
  /** Untranslated detail (a file name or an engine message), shown with the message. */
  detail?: string;
  tone: "info" | "error";
}

export type WorkbenchDialog =
  | { kind: "saveAs"; index: number; closeAfter: boolean }
  | { kind: "close"; index: number }
  | null;

export interface EngineState {
  status: EngineStatus;
  /** Why the engine is not running (`failed`). */
  failure: string | null;
  revision: number;
  /** The prompt line as the engine formats it ("Command:", "LINE Specify first point:"). */
  promptText: string;
  /** The running command's structured prompt (keywords, default, what it accepts). */
  prompt: Prompt | null;
  /** The running command (upper case as the engine names it), `null` when idle. */
  running: string | null;
  /** The current prompt was already written to the history (with the typed answer). */
  promptEchoed: boolean;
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
}

export const INITIAL_ENGINE_STATE: EngineState = {
  status: "starting",
  failure: null,
  revision: 0,
  promptText: "Command:",
  prompt: null,
  running: null,
  promptEchoed: false,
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
      // The running command's prompt that was answered goes to the history unless it is already there
      // (typed answers are written when they are sent). The idle "Command:" is not: the engine logs
      // "Command: X" itself.
      if (s.running !== null && !s.promptEchoed) lines.push({ text: s.promptText, kind: "echo" });
      out.promptEchoed = false;
      out.promptText = d.prompt.text;
      out.prompt = d.prompt.active;
    }
    if (d.running !== undefined) out.running = d.running;
    if (d.selection !== undefined) out.selection = d.selection;
    if (d.docs !== undefined) out.docs = d.docs;
    if (d.activeDoc !== undefined) out.activeDoc = d.activeDoc;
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
