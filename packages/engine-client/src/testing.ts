// A fake engine for UI tests: it records every call, answers with configurable handlers and lets the
// test push `StateDelta`s, so components can be tested without a worker or the wasm build.
import type {
  Camera3dInfo,
  CommandInfo,
  DraftingSettings,
  ErrorInfo,
  ExtMethod,
  ExtResults,
  FontNeeds,
  FrameStats,
  GpuStatus,
  Hello,
  Loading,
  Method,
  ResultOf,
  SettingsInfo,
  StateDelta,
  TablesSummary,
  Tour3dParams,
  Tour3dStatus,
  View,
  View3dInfo,
} from "@bidcad/protocol";
import { PROTOCOL_VERSION } from "@bidcad/protocol";
import type {
  CallArgs,
  CallOptions,
  CrashEvent,
  DeliverEvent,
  EngineApi,
  ExtCallArgs,
  ExtParamsOf,
  ExtReply,
  ParamsOf,
  RecoveredEvent,
  Reply,
} from "./client.ts";
import { EngineError, ExportError } from "./errors.ts";
import type { ExportOptions, ExportProgress, ExportResult, PrintPaper } from "./export.ts";
import { EXPORT_MIME, exportCommand, exportFileName } from "./exporter.ts";
import { fontNameKey } from "./fonts.ts";
import type { StartupPhase, StartupStatus } from "./startup.ts";

/** The state of the 3D view as a delta carries it; off and empty unless `over` says otherwise. */
export function fakeView3d(over: Partial<View3dInfo> = {}): View3dInfo {
  return {
    on: false,
    mode: "materials",
    style: "shaded",
    walking: false,
    building: false,
    tool: "turn",
    approximate: false,
    level: { name: "", elevation: 0, height: null },
    problems: [],
    problemCount: 0,
    objects: 0,
    bounds: null,
    sectionBox: null,
    sectionPlane: null,
    hidden: { categories: [], layers: [], handles: [] },
    options: {
      edgeWidth: 1.2,
      shadows: true,
      contactShading: true,
      ground: true,
      grid: true,
      exposure: 0,
      cameras: "active",
      path: true,
    },
    metresPerUnit: 1,
    tour: null,
    recording: false,
    ...over,
  };
}

/** The camera of a 3D view, looking north from 10 units away. */
export function fakeCamera3d(over: Partial<Camera3dInfo> = {}): Camera3dInfo {
  return {
    eye: { x: 0, y: -10, z: 0 },
    target: { x: 0, y: 0, z: 0 },
    right: { x: 1, y: 0, z: 0 },
    up: { x: 0, y: 0, z: 1 },
    forward: { x: 0, y: 1, z: 0 },
    distance: 10,
    azimuth: 0,
    elevation: 0,
    fov: 0.8,
    parallel: false,
    moving: false,
    tourTime: null,
    turn: 1,
    scene: 1,
    grade: "",
    width: 1200,
    height: 800,
    ...over,
  };
}

/** Paper sizes the fake engine knows by name (short side, long side, mm). */
const FAKE_PAPERS: readonly (readonly [RegExp, number, number])[] = [
  [/\bA0\b/i, 841, 1189],
  [/\bA1\b/i, 594, 841],
  [/\bA2\b/i, 420, 594],
  [/\bA3\b/i, 297, 420],
  [/\bA4\b/i, 210, 297],
  [/\b(letter|ANSI A)\b/i, 215.9, 279.4],
  [/\b(tabloid|ANSI B)\b/i, 279.4, 431.8],
];

/**
 * The paper a fake print job is sized to: the paper asked for (A4 when it names none the fake knows), in
 * the orientation asked for (landscape by default, like model space's default page setup), one page.
 */
export function fakePrintPaper(options: Pick<ExportOptions, "paper" | "landscape">): PrintPaper {
  const name = options.paper ?? "";
  const [, short, long] = FAKE_PAPERS.find(([re]) => re.test(name)) ?? [/A4/, 210, 297];
  const landscape = options.landscape ?? true;
  return { widthMm: landscape ? long : short, heightMm: landscape ? short : long, landscape, pages: 1 };
}

/** A fake export's file contents, or the error to reject with. */
type FakeExportAnswer = string | Uint8Array<ArrayBuffer> | ExportError | undefined;

/** What a fake export answers: the file's contents (`undefined`: a default), or an error to reject with. */
export type FakeExportHandler = (
  options: ExportOptions,
  progress: (p: ExportProgress) => void,
  signal: AbortSignal | undefined,
) => FakeExportAnswer | Promise<FakeExportAnswer>;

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

/** What an added-method handler answers. */
export interface FakeExtAnswer<M extends ExtMethod> {
  value?: ExtResults[M];
  delta?: Partial<StateDelta>;
  bytes?: ArrayBuffer;
  error?: ErrorInfo;
}

export type FakeExtHandler<M extends ExtMethod> = (
  params: ExtParamsOf<M>,
  bytes: ArrayBuffer | undefined,
) => FakeExtAnswer<M> | undefined | Promise<FakeExtAnswer<M> | undefined>;

export interface FakeCall {
  method: Method | ExtMethod;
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
  /**
   * Keep `ready` pending (the engine is still starting) until `finishStartup` is called; the startup
   * status stays in the `worker` phase until `emitStartup` moves it.
   */
  deferredStartup?: boolean;
  /** Fonts already registered (`registry.fonts`). */
  fonts?: string[];
  /** What `fonts.needs` answers. */
  fontNeeds?: Partial<FontNeeds>;
}

export interface FakeEngine extends EngineApi {
  /** Every call, in order. */
  readonly calls: FakeCall[];
  /** Turns of the camera that pictures were shown for (`showPicture`). */
  readonly pictures: readonly number[];
  /** Canvases handed to `attachCanvas`. */
  readonly canvases: OffscreenCanvas[];
  readonly terminated: boolean;
  /** The calls of one method, in order. */
  callsOf(method: Method | ExtMethod): FakeCall[];
  /** Answer `method` with `handler` from now on. */
  handle<M extends Method>(method: M, handler: FakeHandler<M>): void;
  /** Answer an added method (`registry.fonts`, `fonts.*`, `vfs.*`) with `handler` from now on. */
  handleExt<M extends ExtMethod>(method: M, handler: FakeExtHandler<M>): void;
  /** What the next `fonts.needs` answers. */
  setFontNeeds(needs: Partial<FontNeeds>): void;
  /** Files mounted with `vfs.put` (by path as given). */
  readonly files: ReadonlyMap<string, ArrayBuffer>;
  /** Emit renderer statistics and a GPU connection change. */
  emitFrame(stats: Partial<FrameStats>): void;
  emitGpu(status: GpuStatus): void;
  /** Move the 3D view's camera. */
  emitCamera3d(camera: Camera3dInfo): void;
  /** The worker starts, continues or ends something long. */
  emitLoading(loading: Loading | null): void;
  /** The numbers of the work that was stopped. */
  readonly stopped: number[];
  /** Emit an unsolicited delta (absent fields are unchanged); the revision bumps unless given. */
  pushDelta(delta?: Partial<StateDelta>): StateDelta;
  /** Emit a crash, and later a recovery. */
  emitCrash(event: CrashEvent): void;
  emitRecovered(event: RecoveredEvent): void;
  emitDeliver(event: DeliverEvent): void;
  /** Every `exportDrawing` call's options, in order. */
  readonly exports: readonly ExportOptions[];
  /**
   * Answer `exportDrawing` with `handler` from now on: the file's contents (default `fake <format>`), or an
   * `ExportError` to reject with; it may return a promise (a slow export) and report progress.
   */
  handleExport(handler: FakeExportHandler): void;
  /** The drafting toggles the next `settings.get` reports. */
  setDrafting(drafting: Partial<DraftingSettings>): void;
  /** Move the startup status to `phase` (and tell `onStartup` listeners). */
  emitStartup(phase: StartupPhase): void;
  /** A deferred startup ends: `ready` resolves, or rejects with `error`. */
  finishStartup(error?: Error): void;
  /**
   * A deferred startup fails with `error` and is restarted, as the engine client does: a crash
   * (`respawning`) is emitted, the old `ready` rejects and `ready` is a new pending start (end it with
   * `finishStartup`; the restart's `onRecovered` is the test's to emit).
   */
  restartStartup(error: Error): void;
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
  const pictures: number[] = [];
  const handlers = new Map<Method, FakeHandler<Method>>();
  const extHandlers = new Map<ExtMethod, FakeExtHandler<ExtMethod>>();
  const registered = new Set<string>((options.fonts ?? []).map(fontNameKey));
  const files = new Map<string, ArrayBuffer>();
  const exports: ExportOptions[] = [];
  let exportHandler: FakeExportHandler = (_options, progress) => {
    progress({ phase: "rendering", fraction: 0.5 });
    return undefined;
  };
  let fontNeeds: FontNeeds = { families: [], scripts: [], truncated: false, ...options.fontNeeds };
  let gpu: GpuStatus | null = null;
  const frames = new Set<(s: FrameStats) => void>();
  const gpus = new Set<(s: GpuStatus) => void>();
  const cameras = new Set<(c: Camera3dInfo) => void>();
  const loadings = new Set<(l: Loading | null) => void>();
  let told: Loading | null = null;
  const stopped: number[] = [];
  const deltas = new Set<(d: StateDelta) => void>();
  const crashes = new Set<(e: CrashEvent) => void>();
  const recoveries = new Set<(e: RecoveredEvent) => void>();
  const deliveries = new Set<(e: DeliverEvent) => void>();
  const logs = new Set<(e: { level: string; message: string }) => void>();
  const hello: Hello = { protocolVersion: PROTOCOL_VERSION, engineVersion: "fake", testHooks: false };
  let settleStartup: (error?: Error) => void = () => undefined;
  const deferred = (): Promise<Hello> =>
    new Promise<Hello>((resolve, reject) => {
      settleStartup = (error) => (error ? reject(error) : resolve(hello));
    });
  let ready: Promise<Hello> = options.startupError
    ? Promise.reject(options.startupError)
    : options.deferredStartup
      ? deferred()
      : Promise.resolve(hello);
  ready.catch(() => undefined);
  /** Waits for the engine, following a restart (as the client's calls do). */
  async function waitUp(): Promise<void> {
    let up = ready;
    for (;;) {
      try {
        await up;
        return;
      } catch (e) {
        if (up === ready) throw e;
        up = ready;
      }
    }
  }
  const startups = new Set<(s: StartupStatus) => void>();
  let startup: StartupStatus = {
    phase: options.startupError ? "failed" : options.deferredStartup ? "worker" : "ready",
    attempt: 1,
    startedAt: 0,
    timings: {},
  };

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
    await waitUp();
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

  let view3d = fakeView3d();
  let camera3d = fakeCamera3d();

  function extDefault(method: ExtMethod, params: unknown, bytes: ArrayBuffer | undefined): unknown {
    const path = (params as { path?: string } | undefined)?.path ?? "";
    switch (method) {
      case "registry.fonts":
        return { stroke: "BidCad Stroke", registered: [...registered].sort(), system: [] };
      case "fonts.register": {
        const p = params as { name: string; aliases: string[] };
        const names = [p.name, ...p.aliases].map(fontNameKey).filter((n, i, all) => all.indexOf(n) === i);
        for (const n of names) registered.add(n);
        return { names, family: "", faces: 1 };
      }
      case "fonts.needs":
        return fontNeeds;
      case "vfs.put":
        files.set(path, bytes ?? new ArrayBuffer(0));
        return { path, byteLength: bytes?.byteLength ?? 0 };
      case "vfs.get":
        return { path, byteLength: files.get(path)?.byteLength ?? 0 };
      case "vfs.list":
        return {
          entries: [...files].map(([p, b]) => ({ path: p, dir: false, size: b.byteLength })),
          files: files.size,
          bytes: [...files.values()].reduce((n, b) => n + b.byteLength, 0),
        };
      case "vfs.remove": {
        const had = files.delete(path);
        return { removed: had ? 1 : 0 };
      }
      case "vfs.mkdir":
        return { path, byteLength: 0 };
      case "view3d.rooms":
        return { rooms: [] };
      case "view3d.scene":
        return { byteLength: 0, camera: "", width: 1600, height: 900, samples: 128, triangles: 0 };
      case "view3d.tour": {
        const p = params as Tour3dParams;
        const kept = p.action === "keep" ? [[0, 0, 0, 1.6, 0, 0, 74] as Tour3dStatus["samples"][number]] : [];
        const handle = p.tour ?? view3d.tour?.handle;
        if (p.action === "record" || p.action === "keep") {
          view3d = { ...view3d, recording: p.action === "record" };
        } else if (p.action === "close" || handle === undefined) {
          view3d = { ...view3d, tour: null };
          camera3d = { ...camera3d, tourTime: null };
        } else {
          const was = view3d.tour?.handle === handle ? view3d.tour : null;
          view3d = {
            ...view3d,
            tour: {
              handle,
              playing: p.action === "play" || (p.action === "show" && (was?.playing ?? false)),
              duration: 10,
              look: p.look ?? was?.look ?? "camera",
              keys: p.keys ?? was?.keys ?? [],
            },
          };
          camera3d = { ...camera3d, tourTime: p.time ?? camera3d.tourTime ?? 0 };
        }
        return {
          tour: view3d.tour,
          time: camera3d.tourTime ?? 0,
          recording: view3d.recording,
          samples: kept,
        };
      }
      case "view3d.film":
        return {
          name: "",
          seconds: 0,
          frames: 0,
          numbers: 15,
          sunMoves: false,
          opens: false,
          tracks: "",
          byteLength: 0,
          layers: [],
        };
      case "view3d.export":
        return { format: "glb", files: [], problems: [], message: "" };
      case "view3d.turn":
        camera3d = { ...camera3d, ...(params as { azimuth: number; elevation: number }) };
        break;
      case "view3d.section": {
        const p = params as { box?: View3dInfo["sectionBox"]; plane?: View3dInfo["sectionPlane"] };
        view3d = { ...view3d, sectionBox: p.box ?? null, sectionPlane: p.plane ?? null };
        break;
      }
      case "view3d.hide":
        view3d = { ...view3d, hidden: params as View3dInfo["hidden"] };
        break;
      case "view3d.options":
        view3d = { ...view3d, options: params as View3dInfo["options"] };
        break;
      case "view3d.tool":
        view3d = { ...view3d, tool: (params as { tool: View3dInfo["tool"] }).tool };
        break;
      case "view3d.walk":
        view3d = { ...view3d, walking: (params as { on: boolean }).on };
        break;
      case "view3d.plan":
        return { z: 0, min: [0, 0], max: [0, 0], rooms: [], stairs: [], walls: [] };
      default:
        break;
    }
    return { view: view3d, camera: camera3d };
  }

  async function ext<M extends ExtMethod>(method: M, ...args: ExtCallArgs<M>): Promise<ExtReply<M>> {
    const [params, opts] = args as [unknown, CallOptions | undefined];
    const record: FakeCall = { method, params };
    if (opts?.bytes) record.bytes = opts.bytes;
    calls.push(record);
    if (terminated) throw new Error("The fake engine was terminated.");
    await waitUp();
    const handler = extHandlers.get(method) as unknown as FakeExtHandler<M> | undefined;
    const answer = (await handler?.(params as ExtParamsOf<M>, opts?.bytes)) ?? {};
    const delta = makeDelta(answer.delta);
    emit(deltas, delta);
    if (answer.error) throw new EngineError(answer.error, delta);
    const value = (
      answer.value !== undefined ? answer.value : extDefault(method, params, opts?.bytes)
    ) as ExtResults[M];
    const reply: ExtReply<M> = { value, delta };
    const out =
      answer.bytes ??
      (method === "vfs.get" ? files.get(String((params as { path?: string }).path)) : undefined);
    if (out) reply.bytes = out.slice(0);
    return reply;
  }

  const fake: FakeEngine = {
    calls,
    canvases,
    pictures,
    files,
    get instanceId() {
      return "fake";
    },
    get gpu() {
      return gpu;
    },
    get terminated() {
      return terminated;
    },
    get ready() {
      return ready;
    },
    get startup() {
      return startup;
    },
    onStartup(l) {
      startups.add(l);
      return () => startups.delete(l);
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
    onFrame(l) {
      frames.add(l);
      return () => frames.delete(l);
    },
    onGpu(l) {
      gpus.add(l);
      return () => gpus.delete(l);
    },
    onCamera3d(l) {
      cameras.add(l);
      return () => cameras.delete(l);
    },
    onLoading(l) {
      loadings.add(l);
      return () => loadings.delete(l);
    },
    stopped,
    stop() {
      if (told?.stop === undefined) return false;
      stopped.push(told.stop);
      return true;
    },
    call,
    ext,
    attachCanvas(canvas) {
      canvases.push(canvas);
    },
    showPicture(image, turn) {
      pictures.push(turn);
      image.close();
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
    fontList: () => ext("registry.fonts"),
    registerFont: (name, bytes, o = {}) =>
      ext("fonts.register", { name, aliases: [...(o.aliases ?? [])] }, { bytes }),
    fontNeeds: () => ext("fonts.needs"),
    vfsPut: (path, bytes) => ext("vfs.put", { path }, { bytes }),
    vfsGet: (path) => ext("vfs.get", { path }),
    vfsList: (dir, recursive = false) =>
      ext("vfs.list", dir === undefined ? { recursive } : { dir, recursive }),
    vfsRemove: (path) => ext("vfs.remove", { path }),
    vfsMkdir: (path) => ext("vfs.mkdir", { path }),
    releaseFile: (path) => void ext("vfs.remove", { path }),
    exports,
    exportDrawing(options, onProgress, signal) {
      exports.push(options);
      if (signal?.aborted) return Promise.reject(new ExportError("aborted", "The export was cancelled."));
      const layout = options.layout ?? "Model";
      const answer = exportHandler(options, (p) => onProgress?.(p), signal);
      return Promise.resolve(answer).then((r) => {
        if (signal?.aborted) throw new ExportError("aborted", "The export was cancelled.");
        if (r instanceof ExportError) throw r;
        const mime = EXPORT_MIME[options.format];
        const result: ExportResult = {
          blob: new Blob([r ?? `fake ${options.format}`], { type: mime }),
          name: options.name ?? exportFileName("Drawing", options.format),
          mime,
          layout: options.format === "dxf" ? "" : layout,
          command: exportCommand(options, layout),
        };
        // A print job comes back with its paper, as from the export worker.
        if (options.print === true && options.format === "pdf") result.paper = fakePrintPaper(options);
        return result;
      });
    },
    handleExport(handler) {
      exportHandler = handler;
    },
    callsOf: (method) => calls.filter((c) => c.method === method),
    handle(method, handler) {
      handlers.set(method, handler as unknown as FakeHandler<Method>);
    },
    handleExt(method, handler) {
      extHandlers.set(method, handler as unknown as FakeExtHandler<ExtMethod>);
    },
    setFontNeeds(needs) {
      fontNeeds = { families: [], scripts: [], truncated: false, ...needs };
    },
    emitFrame(stats) {
      const s: FrameStats = {
        frames: 0,
        listBuilds: 0,
        buildMs: 0,
        meshBuilds: 0,
        meshMs: 0,
        prepareMs: 0,
        uploadMs: 0,
        encodeMs: 0,
        uploadBytes: 0,
        prims: 0,
        verts: 0,
        heapBytes: 0,
        ...stats,
      };
      emit(frames, s);
    },
    emitGpu(status) {
      gpu = status;
      emit(gpus, status);
    },
    emitLoading(loading) {
      told = loading;
      for (const l of [...loadings]) l(loading);
    },
    emitCamera3d(camera) {
      emit(cameras, camera);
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
    emitStartup(phase) {
      startup = { ...startup, phase, timings: { ...startup.timings, [phase]: 0 } };
      emit(startups, startup);
    },
    finishStartup(error) {
      fake.emitStartup(error ? "failed" : "ready");
      settleStartup(error);
    },
    restartStartup(error) {
      const failOld = settleStartup;
      ready = deferred();
      ready.catch(() => undefined);
      startup = { phase: "worker", attempt: startup.attempt + 1, startedAt: 0, timings: { worker: 0 } };
      emit(crashes, { reason: "startup", message: error.message, respawning: true });
      emit(startups, startup);
      failOld(error);
    },
  };
  return fake;
}
