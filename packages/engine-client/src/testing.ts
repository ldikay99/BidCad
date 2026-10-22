// A fake engine for UI tests: it records every call, answers with configurable handlers and lets the
// test push `StateDelta`s, so components can be tested without a worker or the wasm build.
import type {
  CommandInfo,
  DraftingSettings,
  ErrorInfo,
  Hello,
  Method,
  ResultOf,
  SettingsInfo,
  StateDelta,
  TablesSummary,
  View,
} from "@bidcad/protocol";
import { PROTOCOL_VERSION } from "@bidcad/protocol";
import type {
  CallArgs,
  CrashEvent,
  DeliverEvent,
  EngineApi,
  ParamsOf,
  RecoveredEvent,
  Reply,
} from "./client.ts";
import { EngineError } from "./errors.ts";

/** What a handler answers: a result, a partial delta, a file, or an engine error. */
export interface FakeAnswer<M extends Method> {
  value?: ResultOf<M>;
  delta?: Partial<StateDelta>;
  bytes?: ArrayBuffer;
  error?: ErrorInfo;
}

export type FakeHandler<M extends Method> = (
  params: ParamsOf<M>,
  bytes: ArrayBuffer | undefined,
) => FakeAnswer<M> | undefined | Promise<FakeAnswer<M> | undefined>;

export interface FakeCall {
  method: Method;
  params: unknown;
  bytes?: ArrayBuffer;
}

export interface FakeEngineOptions {
  /** The command registry (`registry.commands`). */
  commands?: CommandInfo[];
  /** The drafting toggles `settings.get` reports. */
  drafting?: Partial<DraftingSettings>;
  /** A journal from a previous page is waiting. */
  previousJournal?: boolean;
  /** Make `ready` reject with this error (the engine could not start). */
  startupError?: Error;
}

export interface FakeEngine extends EngineApi {
  /** Every call, in order. */
  readonly calls: FakeCall[];
  /** Canvases handed to `attachCanvas`. */
  readonly canvases: OffscreenCanvas[];
  readonly terminated: boolean;
  /** The calls of one method, in order. */
  callsOf(method: Method): FakeCall[];
  /** Answer `method` with `handler` from now on. */
  handle<M extends Method>(method: M, handler: FakeHandler<M>): void;
  /** Emit an unsolicited delta (absent fields are unchanged); the revision bumps unless given. */
  pushDelta(delta?: Partial<StateDelta>): StateDelta;
  /** Emit a crash, and later a recovery. */
  emitCrash(event: CrashEvent): void;
  emitRecovered(event: RecoveredEvent): void;
  emitDeliver(event: DeliverEvent): void;
  /** The drafting toggles the next `settings.get` reports. */
  setDrafting(drafting: Partial<DraftingSettings>): void;
}

export const FAKE_DRAFTING: DraftingSettings = {
  osmode: 4133,
  orthomode: false,
  polarmode: true,
  gridmode: true,
  snapmode: false,
  dynmode: true,
  lwdisplay: false,
  otrack: true,
  isodraft: false,
  qpmode: false,
  selectionCycling: false,
  transparencyDisplay: true,
  pickfirst: true,
  pickadd: true,
  dynpiCartesian: false,
  dynpiAbsolute: false,
  dynprompt: true,
  pickbox: 3,
  aperture: 10,
  gripsize: 5,
  cursorsize: 5,
};

const EMPTY_TABLES: TablesSummary = {
  layers: [],
  linetypes: [],
  textStyles: [],
  dimStyles: [],
  mleaderStyles: [],
  tableStyles: [],
  mlineStyles: [],
  blocks: [],
  layouts: [],
  current: { layer: "0", linetype: "ByLayer", textStyle: "Standard", dimStyle: "Standard" },
  revisions: { layers: 0, styles: 0, blocks: 0, layouts: 0 },
};

const VIEW: View = {
  center: { x: 0, y: 0 },
  height: 100,
  viewportWidth: 800,
  viewportHeight: 600,
  dpr: 1,
  pixelSize: 1,
};

/** Create a fake engine. */
export function createFakeEngine(options: FakeEngineOptions = {}): FakeEngine {
  let revision = 0;
  let terminated = false;
  let previous = options.previousJournal ?? false;
  let drafting: DraftingSettings = { ...FAKE_DRAFTING, ...options.drafting };
  const calls: FakeCall[] = [];
  const canvases: OffscreenCanvas[] = [];
  const handlers = new Map<Method, FakeHandler<Method>>();
  const deltas = new Set<(d: StateDelta) => void>();
  const crashes = new Set<(e: CrashEvent) => void>();
  const recoveries = new Set<(e: RecoveredEvent) => void>();
  const deliveries = new Set<(e: DeliverEvent) => void>();
  const logs = new Set<(e: { level: string; message: string }) => void>();
  const ready: Promise<Hello> = options.startupError
    ? Promise.reject(options.startupError)
    : Promise.resolve({ protocolVersion: PROTOCOL_VERSION, engineVersion: "fake", testHooks: false });
  ready.catch(() => undefined);

  const settings = (): SettingsInfo => ({ drafting: { ...drafting }, all: {}, theme: null });

  function makeDelta(partial: Partial<StateDelta> = {}): StateDelta {
    if (partial.revision === undefined) {
      if (Object.keys(partial).length > 0) revision += 1;
    } else {
      revision = partial.revision;
    }
    return {
      logAppend: [],
      settingsChanged: false,
      errors: [],
      committed: [],
      ...partial,
      revision,
    };
  }

  function emit<T>(set: Set<(e: T) => void>, e: T): void {
    for (const l of [...set]) l(e);
  }

  function defaultValue(method: Method): unknown {
    switch (method) {
      case "engine.hello":
        return { protocolVersion: PROTOCOL_VERSION, engineVersion: "fake", testHooks: false };
      case "settings.get":
      case "settings.set":
        return settings();
      case "registry.commands":
        return options.commands ?? [];
      case "query.tables":
        return EMPTY_TABLES;
      case "view.get":
      case "view.set":
      case "view.zoom":
      case "view.pan":
      case "view.zoomExtents":
        return VIEW;
      case "selection.get":
      case "selection.cycle":
        return [];
      case "doc.open":
        return { index: 0, warnings: [] };
      case "doc.save":
        return { name: "Drawing1.dxf", mime: "application/dxf", byteLength: 0 };
      default:
        return undefined;
    }
  }

  async function call<M extends Method>(method: M, ...args: CallArgs<M>): Promise<Reply<M>> {
    const [params, opts] = args;
    const record: FakeCall = { method, params };
    if (opts?.bytes) record.bytes = opts.bytes;
    calls.push(record);
    if (terminated) throw new Error("The fake engine was terminated.");
    await ready;
    if (method === "settings.set" && !handlers.has(method)) {
      // Without a handler, settings.set behaves like the engine for the drafting toggles.
      const values = (params as { values?: unknown } | undefined)?.values;
      if (typeof values === "object" && values !== null) {
        const next: Record<string, unknown> = { ...drafting };
        for (const [k, v] of Object.entries(values)) if (k in next) next[k] = v;
        drafting = next as unknown as DraftingSettings;
      }
    }
    const handler = handlers.get(method) as unknown as FakeHandler<M> | undefined;
    const answer = (await handler?.(params as ParamsOf<M>, opts?.bytes)) ?? {};
    const delta = makeDelta(answer.delta);
    emit(deltas, delta);
    if (answer.error) throw new EngineError(answer.error, delta);
    const value = (answer.value !== undefined ? answer.value : defaultValue(method)) as ResultOf<M>;
    const reply: Reply<M> = { value, delta };
    const bytes = answer.bytes ?? (method === "doc.save" ? new ArrayBuffer(0) : undefined);
    if (bytes) reply.bytes = bytes;
    return reply;
  }

  const fake: FakeEngine = {
    calls,
    canvases,
    get terminated() {
      return terminated;
    },
    get ready() {
      return ready;
    },
    get hasPreviousJournal() {
      return previous;
    },
    onDelta(l) {
      deltas.add(l);
      return () => deltas.delete(l);
    },
    onCrash(l) {
      crashes.add(l);
      return () => crashes.delete(l);
    },
    onRecovered(l) {
      recoveries.add(l);
      return () => recoveries.delete(l);
    },
    onDeliver(l) {
      deliveries.add(l);
      return () => deliveries.delete(l);
    },
    onLog(l) {
      logs.add(l);
      return () => logs.delete(l);
    },
    call,
    attachCanvas(canvas) {
      canvases.push(canvas);
    },
    terminate() {
      terminated = true;
    },
    async restoreFromJournal() {
      calls.push({ method: "journal.replay", params: "restore" });
      previous = false;
      return { replayed: 0, skipped: [], needsCanvas: false };
    },
    async discardJournal() {
      calls.push({ method: "journal.replay", params: "discard" });
      previous = false;
    },
    newDrawing: (metric = false) => call("doc.new", { metric }),
    open: (bytes, name) => call("doc.open", { name, restore: false }, { bytes }),
    save: (params = { binary: false }) => call("doc.save", params),
    execute: (id, params = null) => call("cmd.execute", { id, params }),
    start: (name) => call("cmd.start", { name }),
    commandLine: (text) => call("cmd.line", { text }),
    cancel: () => call("cmd.cancel"),
    commands: () => call("registry.commands"),
    hello: () => call("engine.hello"),
    callsOf: (method) => calls.filter((c) => c.method === method),
    handle(method, handler) {
      handlers.set(method, handler as unknown as FakeHandler<Method>);
    },
    pushDelta(partial) {
      const d = makeDelta(partial);
      emit(deltas, d);
      return d;
    },
    emitCrash: (e) => emit(crashes, e),
    emitRecovered: (e) => emit(recoveries, e),
    emitDeliver: (e) => emit(deliveries, e),
    setDrafting(d) {
      drafting = { ...drafting, ...d };
    },
  };
  return fake;
}
