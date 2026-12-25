import {
  type CallArgs,
  type CanvasTheme,
  type CrashEvent,
  type DeliverEvent,
  type DraftingSettings,
  type EngineApi,
  EngineCrashed,
  EngineError,
  type FontLoader,
  type Input,
  type JsonValue,
  type Method,
  type Point,
  type RecoveredEvent,
  type Reply,
  type StateDelta,
} from "@bidcad/engine-client";
import type { HostBridge } from "../host/index.ts";
import { type CameraStore, createCameraStore } from "./camera.ts";
import { type CursorStore, createCursorStore } from "./cursor.ts";
import { startFonts } from "./fonts.ts";
import {
  activeDocument,
  addNotice,
  applyDelta,
  createEngineStore,
  type EngineState,
  type EngineStore,
  needsTables,
  pushHistory,
  remember,
} from "./store.ts";
import { createThreeStore, type ThreeStore } from "./threePanels.ts";

/** Creates the engine a workbench talks to (the real worker by default, a fake in tests). */
export type EngineFactory = () => EngineApi;

/**
 * What the command line component registers so the rest of the workbench can type into it: the
 * focus model sends printable keys pressed on the canvas there.
 */
export interface CommandLineControls {
  focus(): void;
  /** Appends text to the input and focuses it. */
  type(text: string): void;
  /** Submits what the input holds (empty: Enter). */
  submit(): void;
  /** The input holds text. */
  hasText(): boolean;
}

/**
 * What dynamic input registers: the focus model sends typing there instead of the command line while
 * it shows fields beside the cursor.
 */
export interface DynamicInputControls {
  /** It shows input fields beside the cursor right now. */
  active(): boolean;
  /** Types text into its focused field (and focuses it). */
  type(text: string): void;
}

/** What a hand does in the drawing. */
export type InputMethod =
  | "input.pointer"
  | "input.wheel"
  | "input.key"
  | "view.zoom"
  | "view.pan"
  | "selection.lasso";

export interface SessionCallbacks {
  /** File bytes the engine delivered (the SAVE command typed at the command line). */
  onDeliver?(event: DeliverEvent): void;
  /** The engine is up (and, after a crash, restored). */
  onReady?(): void;
}

/** Whether a request ended because the person stopped it: no error to show. */
export function wasStopped(e: unknown): boolean {
  return e instanceof EngineError && e.code === "cancelled";
}

function message(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/**
 * Resolves once the engine is up. A start that fails is restarted by the engine client, whose `ready`
 * is then the restart's: this follows it, and rejects only when the engine gave up (or never restarts).
 */
async function upFollowingRestarts(engine: EngineApi): Promise<void> {
  let up = engine.ready;
  for (;;) {
    try {
      await up;
      return;
    } catch (e) {
      const next = engine.ready;
      if (next === up) throw e;
      up = next;
    }
  }
}

/**
 * One workbench's connection to its engine: creates it, mirrors every `StateDelta` into the
 * per-instance stores, and offers the actions the UI needs. The constructor has no side effects (React
 * may create and discard it); `start` and `stop` bracket the engine's life.
 */
export class EngineSession {
  readonly store: EngineStore = createEngineStore();
  readonly cursor: CursorStore = createCursorStore();
  readonly camera: CameraStore = createCameraStore();
  readonly three: ThreeStore = createThreeStore();
  readonly host: HostBridge;
  /** Files come from the local disk (standalone), not from the host. */
  readonly localFiles: boolean;
  callbacks: SessionCallbacks = {};
  #engine: EngineApi | null = null;
  /** What `start` was last given (Retry starts it again). */
  #factory: EngineFactory | null = null;
  /** The running engine was ready once (a later recovery is a restart, not the first start). */
  #wasReady = false;
  /** Registers the bundled fonts the drawings need (see `fonts.ts`). */
  #fonts: FontLoader | null = null;
  #generation = 0;
  #unsubscribe: Array<() => void> = [];
  #queue: Promise<unknown> = Promise.resolve();
  /** The last thing submitted that has no answer yet; clicks and keys wait for it. */
  #submitted: Promise<unknown> | null = null;
  #commandLine: CommandLineControls | null = null;
  #typedCommand: ((id: string) => boolean) | null = null;
  #dynamicInput: DynamicInputControls | null = null;
  #lastDirty: boolean | null = null;
  #lastRunning: string | null = null;
  /** A canvas transferred before the engine existed, waiting to be attached. */
  #canvas: OffscreenCanvas | null = null;
  /** A canvas went to an engine; a new engine needs a new canvas element. */
  #canvasUsed = false;

  constructor(host: HostBridge, localFiles: boolean) {
    this.host = host;
    this.localFiles = localFiles;
  }

  get engine(): EngineApi | null {
    return this.#engine;
  }

  /** The font loader of the running engine (its manifest lists the bundled families). */
  get fonts(): FontLoader | null {
    return this.#fonts;
  }

  // ---------------- lifecycle ----------------

  start(factory: EngineFactory): void {
    this.stop();
    this.#factory = factory;
    const generation = ++this.#generation;
    this.store.setState({ status: "starting", startupPhase: "worker", failure: null, loading: null });
    let engine: EngineApi;
    try {
      engine = factory();
    } catch (e) {
      this.store.setState({ status: "failed", failure: message(e) });
      return;
    }
    this.#engine = engine;
    if (this.#canvas !== null) {
      engine.attachCanvas(this.#canvas);
      this.#canvas = null;
      this.#canvasUsed = true;
    } else if (this.#canvasUsed) {
      // The canvas went to an engine that is gone (a canvas can be transferred only once).
      this.#canvasUsed = false;
      this.store.setState((st) => ({ canvasEpoch: st.canvasEpoch + 1 }));
    }
    this.store.setState({ startupPhase: engine.startup.phase });
    this.#unsubscribe = [
      engine.onStartup((s) => this.store.setState({ startupPhase: s.phase })),
      engine.onDelta((d) => this.#onDelta(d)),
      engine.onCamera3d((camera) => this.camera.setState({ camera })),
      // What the engine says replaces what was said for it.
      engine.onLoading((loading) =>
        this.store.setState(loading === null ? { loading } : { loading, waiting: null }),
      ),
      engine.onCrash((e) => this.#onCrash(e)),
      engine.onRecovered((e) => this.#onRecovered(e)),
      engine.onDeliver((e) => this.callbacks.onDeliver?.(e)),
    ];
    this.#fonts = startFonts(engine);
    upFollowingRestarts(engine).then(
      async () => {
        if (generation !== this.#generation) return;
        this.#wasReady = true;
        this.store.setState({ status: "ready", failure: null, previousJournal: engine.hasPreviousJournal });
        await this.refresh();
        if (generation === this.#generation) this.callbacks.onReady?.();
      },
      (e: unknown) => {
        if (generation !== this.#generation) return;
        this.store.setState({ status: "failed", failure: message(e) });
      },
    );
  }

  /** Start the engine again after it could not start (the Retry button). */
  retry(): void {
    if (this.#factory !== null) this.start(this.#factory);
  }

  stop(): void {
    this.#generation += 1;
    this.#wasReady = false;
    for (const u of this.#unsubscribe.splice(0)) u();
    this.#fonts?.stop();
    this.#fonts = null;
    this.#engine?.terminate();
    this.#engine = null;
    this.#queue = Promise.resolve();
    this.#submitted = null;
  }

  /** The drawing canvas, transferred to the worker (once per `<canvas>` element and engine). */
  attachCanvas(canvas: OffscreenCanvas): void {
    const engine = this.#engine;
    if (engine === null) {
      this.#canvas = canvas;
      return;
    }
    engine.attachCanvas(canvas);
    this.#canvasUsed = true;
  }

  /** Fetch what deltas do not carry: the full state, the toggles, the registry and the layouts. */
  async refresh(): Promise<void> {
    await this.#quiet(() => this.call("engine.hello"));
    await Promise.all([this.refreshSettings(), this.refreshCommands(), this.refreshTables()]);
  }

  async refreshSettings(): Promise<void> {
    const r = await this.#quiet(() => this.call("settings.get"));
    if (r) this.store.setState({ drafting: r.value.drafting });
  }

  async refreshCommands(): Promise<void> {
    const r = await this.#quiet(() => this.call("registry.commands"));
    if (r) this.store.setState({ commands: r.value });
  }

  /** The active drawing's tables: layers, linetypes and layouts (the layers palette and the layout tabs). */
  async refreshTables(): Promise<void> {
    if (activeDocument(this.store.getState()) === null) {
      this.store.setState((s) => ({
        layouts: [],
        layers: [],
        linetypes: [],
        currentLayer: "0",
        tablesEpoch: s.tablesEpoch + 1,
      }));
      return;
    }
    const r = await this.#quiet(() => this.call("query.tables"));
    if (r) {
      this.store.setState((s) => ({
        layouts: [...r.value.layouts].sort((a, b) => a.tabOrder - b.tabOrder),
        layers: r.value.layers,
        linetypes: r.value.linetypes.map((l) => l.name),
        currentLayer: r.value.current.layer,
        tablesEpoch: s.tablesEpoch + 1,
      }));
    }
  }

  /** Any request; rejects when no engine is running. */
  call<M extends Method>(method: M, ...args: CallArgs<M>): Promise<Reply<M>> {
    const engine = this.#engine;
    if (engine === null) return Promise.reject(new EngineCrashed("terminated", "The engine is not running."));
    return engine.call(method, ...args);
  }

  /** Fire-and-forget input (pointer, wheel, resize): failures are not the person's business. */
  send<M extends Method>(method: M, ...args: CallArgs<M>): Promise<void> {
    return this.call(method, ...args).then(
      () => undefined,
      () => undefined,
    );
  }

  async #quiet<T>(fn: () => Promise<T>): Promise<T | null> {
    try {
      return await fn();
    } catch {
      return null;
    }
  }

  #onDelta(d: StateDelta): void {
    const before = this.store.getState();
    applyDelta(this.store, d);
    if (d.cursor !== undefined && d.view !== undefined)
      this.cursor.setState({ cursor: d.cursor, view: d.view });
    else if (d.cursor !== undefined) this.cursor.setState({ cursor: d.cursor });
    else if (d.view !== undefined) this.cursor.setState({ view: d.view });
    if (d.settingsChanged) void this.refreshSettings();
    const after = this.store.getState();
    if (needsTables(d) || after.activeDoc !== before.activeDoc) void this.refreshTables();
    this.#notifyHost(after.selection !== before.selection ? after.selection : null);
  }

  #notifyHost(selection: readonly string[] | null): void {
    const s = this.store.getState();
    const dirty = activeDocument(s)?.dirty ?? false;
    if (dirty !== this.#lastDirty) {
      this.#lastDirty = dirty;
      this.host.onDirtyChange?.(dirty);
    }
    if (selection !== null) this.host.onSelectionChange?.([...selection]);
    if (s.running !== this.#lastRunning) {
      this.#lastRunning = s.running;
      if (s.running !== null) this.host.onCommand?.(s.running.toLowerCase());
    }
  }

  #onCrash(e: CrashEvent): void {
    // A first start that failed and is being retried is still starting: there is no drawing to recover.
    const restarting = e.respawning ? (this.#wasReady ? "recovering" : "starting") : "failed";
    this.store.setState({
      status: restarting,
      failure: e.respawning ? null : e.message,
      loading: null,
      // It starts with the plan, whatever was on the canvas.
      view3d: null,
      // A respawned worker counts revisions from 1 again.
      revision: 0,
    });
    this.#queue = Promise.resolve();
    this.#submitted = null;
  }

  #onRecovered(e: RecoveredEvent): void {
    if (!this.#wasReady) {
      // The first start failed and the restart is up: nothing was lost, and the start itself
      // (`upFollowingRestarts`) finishes the setup. Its canvas went to the worker that failed.
      if (e.needsCanvas) this.store.setState((s) => ({ canvasEpoch: s.canvasEpoch + 1 }));
      return;
    }
    this.store.setState((s) => ({
      status: "ready",
      canvasEpoch: e.needsCanvas ? s.canvasEpoch + 1 : s.canvasEpoch,
    }));
    addNotice(this.store, {
      code: e.skipped.length > 0 ? "engineRestartedSkipped" : "engineRestarted",
      ...(e.skipped.length > 0 ? { detail: e.skipped.join(", ") } : {}),
      tone: "error",
    });
    void this.refresh();
  }

  // ---------------- recovery journal ----------------

  /** Called once the drawings of the recovery journal are back. */
  onRestored: (() => void) | null = null;

  async restoreJournal(): Promise<void> {
    const engine = this.#engine;
    this.store.setState({ previousJournal: false });
    if (!engine) return;
    await this.#quiet(() => engine.restoreFromJournal());
    await this.refresh();
    this.onRestored?.();
  }

  async discardJournal(): Promise<void> {
    const engine = this.#engine;
    this.store.setState({ previousJournal: false });
    if (!engine) return;
    await this.#quiet(() => engine.discardJournal());
  }

  // ---------------- command line ----------------

  registerCommandLine(controls: CommandLineControls | null): void {
    this.#commandLine = controls;
  }

  get commandLine(): CommandLineControls | null {
    return this.#commandLine;
  }

  registerDynamicInput(controls: DynamicInputControls | null): void {
    this.#dynamicInput = controls;
  }

  /** Dynamic input, while it shows fields beside the cursor (typing goes there). */
  get dynamicInput(): DynamicInputControls | null {
    const d = this.#dynamicInput;
    return d?.active() ? d : null;
  }

  // ---------------- selection and grips ----------------

  /**
   * Shift+Space: the objects under the cursor a click would choose between, listed beside it when there
   * are several (selection cycling).
   */
  async cycleUnderCursor(): Promise<void> {
    const pointer = this.cursor.getState().pointer;
    if (pointer === null) return;
    const r = await this.#quiet(() => this.call("selection.cycle"));
    if (r !== null && r.value.length > 1) {
      this.store.setState({ cycling: { x: pointer.x, y: pointer.y, shift: false, candidates: r.value } });
    }
  }

  /** One object chosen from the selection-cycling list: picked as a click on it alone would. */
  pickCycled(handle: string, shift: boolean): Promise<void> {
    this.store.setState({ cycling: null });
    return this.#enqueue(() => this.call("selection.pickCycled", { handle, shift }));
  }

  dismissCycling(): void {
    this.store.setState({ cycling: null });
  }

  /** A grip menu's option: the grip turns hot and the option answers its prompt. */
  gripOption(handle: string, index: number, keyword: string): Promise<void> {
    return this.#enqueue(() => this.call("grip.start", { handle, index, keyword }));
  }

  /**
   * A press held still turned into a lasso: the selection window the press opened is dropped. Resolves
   * `false` when the press opened none (it picked an object or a grip), so no lasso is drawn.
   */
  async beginLasso(): Promise<boolean> {
    try {
      await this.#submitted;
      await this.call("selection.lasso", { points: [], crossing: false, shift: false });
      return true;
    } catch {
      return false;
    }
  }

  /** Select with the lasso drawn (CSS pixels of the canvas). */
  lasso(points: readonly Point[], crossing: boolean, shift: boolean): Promise<void> {
    return this.input("selection.lasso", { points: [...points], crossing, shift });
  }

  /**
   * Runs `send` after everything submitted before it has been answered, so the prompt it answers is the
   * one the person saw. The engine writes the answered prompt to the history itself.
   */
  #enqueue(send: () => Promise<unknown>): Promise<void> {
    const run = async () => {
      try {
        await send();
      } catch (e) {
        if (e instanceof EngineCrashed) return;
        pushHistory(this.store, [{ text: message(e), kind: wasStopped(e) ? "engine" : "error" }]);
      }
    };
    return this.together(run);
  }

  /**
   * A click, a key or a turn of the wheel in the drawing. It goes at once when nothing submitted is
   * waiting for an answer, else after it: a click right behind a typed command answers that command. What
   * is submitted later waits for the presses, not for the moves.
   */
  input<M extends InputMethod>(method: M, ...args: CallArgs<M>): Promise<void> {
    const go = () => this.send(method, ...args);
    const answered = this.#submitted === null ? go() : this.#submitted.then(go);
    const kind = (args[0] as { kind?: string } | undefined)?.kind;
    if (kind === "down" || kind === "up") this.#queue = Promise.all([this.#queue, answered]);
    return answered;
  }

  /**
   * Commands typed at `Command:` that the workbench answers with a dialog of its own (EXPORT opens the
   * Export dialog, whose files are made in the export worker). Answers whether it took the command.
   */
  setTypedCommandHandler(handler: ((id: string) => boolean) | null): void {
    this.#typedCommand = handler;
  }

  /** The command a word typed at `Command:` names (its id or an alias), if it is one. */
  #typedCommandId(text: string): string | null {
    const word = text.trim().toLowerCase();
    if (word === "" || /\s/.test(word)) return null;
    const { commands } = this.store.getState();
    const info = commands.find((c) => c.id === word || c.aliases.some((a) => a.toLowerCase() === word));
    // Typed before the registry has arrived: the word is tried as an id (the handler knows its dialogs).
    return info?.id ?? (commands.length === 0 ? word : null);
  }

  /** Text typed at the command line (empty: Enter). Coordinates and keywords are parsed by the engine. */
  submit(text: string): Promise<void> {
    remember(this.store, text);
    return this.#enqueue(async () => {
      const handler = this.#typedCommand;
      if (handler !== null && this.store.getState().running === null) {
        const id = this.#typedCommandId(text);
        if (id !== null && handler(id)) {
          // The command line shows what was asked for, as the engine echoes typed commands.
          pushHistory(this.store, [{ text: `Command: ${text.trim().toUpperCase()}`, kind: "engine" }]);
          return;
        }
      }
      await this.call("cmd.line", { text });
    });
  }

  /** A keyword clicked in the prompt. */
  answerKeyword(keyword: string): Promise<void> {
    const input: Input = { kind: "keyword", value: keyword };
    return this.#enqueue(() => this.call("cmd.input", { input }));
  }

  /**
   * Ends the work the engine tells of (`loading` with a `stop`): the drawing is as it was before. Tells
   * whether there was any that can be ended.
   */
  stopWork(): boolean {
    return this.#engine?.stop() ?? false;
  }

  /** Esc: cancels the running command; at `Command:` it clears the selection. */
  escape(): Promise<void> {
    return this.#enqueue(async () => {
      const s = this.store.getState();
      if (s.running !== null) {
        await this.call("cmd.cancel");
      } else if (s.selection.length > 0) {
        await this.call("selection.set", { handles: [] });
      } else {
        await this.call("cmd.cancel");
      }
    });
  }

  /** Start a command from a menu, a toolbar or a shortcut. */
  startCommand(id: string): Promise<void> {
    return this.#enqueue(() => this.call("cmd.start", { name: id }));
  }

  /**
   * A command from a keyboard shortcut: a running command is cancelled first (as Ctrl+Z cancels and
   * undoes at the desktop), then the command starts (interactive) or runs its JSON form.
   */
  shortcutCommand(id: string, interactive: boolean): Promise<void> {
    return this.#enqueue(async () => {
      if (this.store.getState().running !== null) await this.call("cmd.cancel");
      if (interactive) await this.call("cmd.start", { name: id });
      else await this.call("cmd.execute", { id, params: {} });
    });
  }

  /**
   * Run a command's JSON form (never prompts). A switch gives its parameters as a function of the state
   * when its turn comes, or two quick presses would both turn it on.
   */
  executeCommand(id: string, params: JsonValue | ((s: EngineState) => JsonValue) = null): Promise<void> {
    return this.#enqueue(() =>
      this.call("cmd.execute", {
        id,
        params: typeof params === "function" ? params(this.store.getState()) : params,
      }),
    );
  }

  /**
   * Runs a command's JSON form and answers with its result. It rejects with the engine's refusal so the
   * caller can show it inline (palettes). Waits for what was submitted before it, like the other actions.
   */
  runCommand(id: string, params: JsonValue = null): Promise<JsonValue> {
    return this.together(async () => (await this.call("cmd.execute", { id, params })).value);
  }

  /**
   * Asks with a command that changes nothing (`getvar`, a list) and answers with its result. It sees what was
   * submitted before it, and nothing waits for it: while the 3D view draws, every answer costs a whole
   * picture, and what a palette reads must not hold up what the person does.
   */
  read(id: string, params: JsonValue = null): Promise<JsonValue> {
    const ask = async () => (await this.call("cmd.execute", { id, params })).value;
    return this.#submitted === null ? ask() : this.#submitted.then(ask);
  }

  /**
   * Runs `run` after what was submitted before it. Requests it sends without waiting for one another
   * arrive together, so the engine draws nothing between them.
   */
  together<T>(run: () => Promise<T>): Promise<T> {
    const next = this.#queue.then(run, run);
    const answered: Promise<unknown> = next.then(
      () => undefined,
      () => undefined,
    );
    this.#queue = answered;
    this.#submitted = answered;
    void answered.then(() => {
      if (this.#submitted === answered) this.#submitted = null;
    });
    return next;
  }

  /** Sends the canvas colours (read from the design tokens) to the engine, which redraws with them. */
  async setCanvasTheme(theme: CanvasTheme): Promise<void> {
    try {
      const r = await this.call("settings.set", { values: {}, theme });
      this.store.setState({ drafting: r.value.drafting });
    } catch (e) {
      if (!(e instanceof EngineCrashed)) pushHistory(this.store, [{ text: message(e), kind: "error" }]);
    }
  }

  /** Change session settings (the status bar toggles) from what they are then, and mirror the answer. */
  changeSettings(values: (now: DraftingSettings) => Record<string, JsonValue>): Promise<void> {
    return this.#enqueue(async () => {
      const { drafting } = this.store.getState();
      if (drafting === null) return;
      const r = await this.call("settings.set", { values: values(drafting) });
      this.store.setState({ drafting: r.value.drafting });
    });
  }
}
