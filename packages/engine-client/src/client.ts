import {
  type Camera3dInfo,
  type Committed,
  type DocSummary,
  type ErrorInfo,
  type ExtMethod,
  type ExtRequest,
  type ExtResults,
  type FrameStats,
  type GpuStatus,
  type Hello,
  type JsonValue,
  type Loading,
  type Method,
  PROTOCOL_VERSION,
  type Request,
  type Response,
  type ResultOf,
  type ResultValue,
  type StateDelta,
  type WorkerMessage,
} from "@bidcad/protocol";
import {
  type CrashReason,
  EngineCrashed,
  EngineError,
  ExportError,
  ProtocolMismatch,
  RequestAborted,
} from "./errors.ts";
import type {
  ExportFont,
  ExportOptions,
  ExportProgress,
  ExportResult,
  ExportSource,
  PrintOptions,
  PrintResult,
} from "./export.ts";
import { DrawingExporter, printDrawing as printWith } from "./exporter.ts";
import { claimInstance, defaultInstanceBase, type InstanceClaim } from "./instance.ts";
import {
  indexedDbJournal,
  type Journal,
  type JournalContents,
  type JournalEntry,
  type JournalSnapshot,
  journalDatabaseName,
  requestPersistentStorage,
} from "./journal.ts";
import { isBootMessage, type StartupStatus, StartupTracker } from "./startup.ts";

/** The params a method takes (`undefined` when it takes none). */
export type ParamsOf<M extends Method> =
  Extract<Request, { method: M }> extends { params: infer P } ? P : undefined;

/** `call`'s arguments after the method: its params (required when it has any), then options. */
export type CallArgs<M extends Method> =
  ParamsOf<M> extends undefined
    ? [params?: undefined, options?: CallOptions]
    : [params: ParamsOf<M>, options?: CallOptions];

/** The params an added method (`registry.fonts`, `fonts.*`, `vfs.*`) takes. */
export type ExtParamsOf<M extends ExtMethod> =
  Extract<ExtRequest, { method: M }> extends { params: infer P } ? P : undefined;

/** `ext`'s arguments after the method. */
export type ExtCallArgs<M extends ExtMethod> =
  ExtParamsOf<M> extends undefined
    ? [params?: undefined, options?: CallOptions]
    : [params: ExtParamsOf<M>, options?: CallOptions];

/** A successful answer: the result, the delta (already given to `onDelta` listeners) and any file. */
export interface Reply<M extends Method> {
  value: ResultOf<M>;
  delta: StateDelta;
  bytes?: ArrayBuffer;
}

/** A successful answer to an added method; its result type comes from `ExtResults`. */
export interface ExtReply<M extends ExtMethod> {
  value: ExtResults[M];
  delta: StateDelta;
  bytes?: ArrayBuffer;
}

export interface CallOptions {
  /** A file to send (`doc.open`); it is transferred, so the caller's buffer is detached afterwards. */
  bytes?: ArrayBuffer;
  /** Give up waiting (the request still runs in the engine; its delta is still applied). */
  signal?: AbortSignal;
}

/** How the renderer uses the canvas. */
export interface CanvasOptions {
  /**
   * `webgl` forces WebGL2; `canvas2d` draws with the canvas's 2D context (the fallback of a worker
   * without GPU contexts, forced for tests); `webgpu` and `auto` (default) prefer WebGPU and fall
   * back to WebGL2, then to the 2D context.
   */
  gpu?: "auto" | "webgpu" | "webgl" | "canvas2d";
  /** Multisampling: 4 (default, when the adapter supports it) or 1 (off). */
  msaa?: 1 | 4;
}

export interface RegisterFontOptions {
  /** Other names text styles may use for the font (`arial.ttf`, `Helvetica`). */
  aliases?: readonly string[];
  /**
   * Where the bytes were fetched from: the recovery journal keeps this URL instead of a copy of the
   * bytes (bundled fonts). Without it the journal keeps a copy (local or uploaded fonts).
   */
  url?: string;
}

export interface CrashEvent {
  reason: CrashReason;
  message: string;
  /** The engine is being restarted and restored from the journal. */
  respawning: boolean;
}

export interface RecoveredEvent {
  /** Journal entries replayed. */
  replayed: number;
  /** Commands dropped because they crashed the engine twice (by name). */
  skipped: string[];
  /** The canvas must be attached again (`attachCanvas` with a new `<canvas>`'s OffscreenCanvas). */
  needsCanvas: boolean;
}

export interface DeliverEvent {
  name: string;
  mime: string;
  bytes: ArrayBuffer;
}

export interface EngineOptions {
  /** The wasm binary (default: next to the worker module, `cargo xtask wasm` output). */
  wasmUrl?: string | URL;
  /** The worker module (default: this package's `worker.ts`). */
  workerUrl?: string | URL;
  /** The recovery journal: an IndexedDB journal by default; `false` turns recovery off. */
  journal?: Journal | false;
  /**
   * What keeps this engine's journal apart from other engines' (two workbenches on a page, the same
   * page in two tabs): the default IndexedDB journal is named after it. Default: one id per standalone
   * page (its path). While another engine of this page or another tab runs under the same id, this
   * one gets `<id>#2` (then `#3`, …); a crashed tab holds nothing, so a reload finds its journal.
   * Hosts pass their own (for example one per drawing).
   */
  instanceId?: string;
  /** How `attachCanvas` sets up the renderer unless it is given options of its own. */
  canvas?: CanvasOptions;
  /** Snapshot after this many committed commands (default 50)… */
  snapshotEvery?: number;
  /** …or this many milliseconds after the first unsnapshotted one (default 120 000). */
  snapshotAfterMs?: number;
  /**
   * Watchdog: longest silence while a request runs, ms (default 60 000; 15 000 for cheap calls where a
   * graphics card draws and no picture is on its way). Anything the engine tells counts, a picture, what
   * it is loading or that it works too. While the engine starts it is the longest time without startup
   * progress (a phase or a heartbeat of the worker, see `worker.ts`).
   */
  timeoutMs?: number;
  /**
   * Longest whole startup, ms, however steadily it progresses (default 300 000): a busy or slow device
   * may take long to compile the engine, but a start that never ends must fail so it can be retried.
   */
  startupLimitMs?: number;
  /** Restart a crashed engine automatically (default true). */
  respawn?: boolean;
  /**
   * What to do with a journal a previous page left behind (a crashed tab): `"manual"` (default)
   * keeps it until `restoreFromJournal()` or `discardJournal()` is called; `"discard"` drops it.
   */
  previousJournal?: "manual" | "discard";
}

type Listener<T> = (e: T) => void;
type AnyMethod = Method | ExtMethod;

interface Pending {
  method: AnyMethod;
  resolve: (r: { response: Response; bytes?: ArrayBuffer }) => void;
  reject: (e: Error) => void;
}

/** Methods whose answer may take long (files, scripts, commands that rebuild a lot). */
const LONG: ReadonlySet<string> = new Set([
  "doc.open",
  "doc.save",
  "doc.snapshot",
  "cmd.execute",
  "cmd.line",
  "cmd.script",
  "cmd.start",
  "cmd.input",
  "mtext.commit",
  "journal.replay",
  "fonts.register",
  "fonts.needs",
  "vfs.put",
  "vfs.get",
  "view3d.scene",
  "view3d.export",
]);

/** Longest silence for a request that is no work of its own, ms. */
const CHEAP_MS = 15_000;
/** Drawing without a graphics card: every request waits behind pictures that may take many seconds. */
const SOFTWARE = /swiftshader|llvmpipe|softpipe|basic render|software/i;

const MAX_RESPAWNS = 3;
const RESPAWN_WINDOW_MS = 60_000;

function isMessage(data: unknown): data is WorkerMessage & { bytes?: ArrayBuffer } {
  return typeof data === "object" && data !== null && typeof (data as { type?: unknown }).type === "string";
}

function emit<T>(listeners: Set<Listener<T>>, e: T): void {
  for (const l of [...listeners]) {
    try {
      l(e);
    } catch {
      // A failing listener must not break the engine connection.
    }
  }
}

function on<T>(listeners: Set<Listener<T>>, l: Listener<T>): () => void {
  listeners.add(l);
  return () => listeners.delete(l);
}

/** The fields of a `frame` message without its tag. */
function frameStats(m: { type: "frame" } & FrameStats): FrameStats {
  const { type: _type, ...stats } = m;
  return stats;
}

function camera3d(m: { type: "camera3d" } & Camera3dInfo): Camera3dInfo {
  const { type: _type, ...camera } = m;
  return camera;
}

function gpuStatus(m: { type: "gpu" } & GpuStatus): GpuStatus {
  const { type: _type, ...status } = m;
  return status;
}

/**
 * The engine worker as a typed client. Requests run in order; every answer carries a
 * `StateDelta`, which also goes to `onDelta` listeners (whether the request succeeded or not).
 */
export class EngineClient {
  readonly #options: Required<
    Pick<EngineOptions, "snapshotEvery" | "snapshotAfterMs" | "timeoutMs" | "startupLimitMs" | "respawn">
  > &
    EngineOptions;
  #journal: Journal | null;
  #claim: InstanceClaim | null = null;
  #worker: Worker | null = null;
  #nextId = 1;
  readonly #pending = new Map<number, Pending>();
  #watchdog: ReturnType<typeof setTimeout> | null = null;
  /** The worker said that it is at work since it answered the last request. */
  #working = false;
  #up: Promise<Hello>;
  #hello: Hello | null = null;
  #closed = false;
  #crashes: number[] = [];
  #gpu: GpuStatus | null = null;
  readonly #startup = new StartupTracker();
  /** The deadline of the worker being started (reset by each startup phase it reports). */
  #startupTimer: ReturnType<typeof setTimeout> | null = null;

  // Journal state.
  #seq = 0;
  #journaling = false;
  /** `#startJournal` ran (it runs once, after the first successful start). */
  #journalStarted = false;
  #recovering = false;
  #opsSinceSnapshot = 0;
  /** Mounted files only the journal still needs (`releaseFile`). */
  #released: string[] = [];
  #firstUnsnapshotted: number | null = null;
  #snapshotting = false;
  #journalChain: Promise<unknown> = Promise.resolve();
  /** Crashes per journal entry during recovery (poison-pill rule). */
  readonly #replayCrashes = new Map<number, number>();
  #replaying: number | null = null;
  #leftover: JournalContents | null = null;

  readonly #deltas = new Set<Listener<StateDelta>>();
  readonly #crashListeners = new Set<Listener<CrashEvent>>();
  readonly #recovered = new Set<Listener<RecoveredEvent>>();
  readonly #deliveries = new Set<Listener<DeliverEvent>>();
  readonly #logs = new Set<Listener<{ level: string; message: string }>>();
  readonly #frames = new Set<Listener<FrameStats>>();
  readonly #gpus = new Set<Listener<GpuStatus>>();
  readonly #cameras = new Set<Listener<Camera3dInfo>>();
  readonly #loadings = new Set<Listener<Loading | null>>();
  #loading: Loading | null = null;
  /** Holds the number of the work that is to end. */
  #stopFlag: Int32Array<SharedArrayBuffer> | null = null;

  // Exports (see `export.ts`).
  #exporter: DrawingExporter | null = null;

  /** The fonts registered so far, to register in the export worker too (by name). */
  readonly #fonts = new Map<string, ExportFont>();
  #docs: readonly DocSummary[] = [];
  #activeDoc: number | null = null;

  /** Whether the browser granted persistent storage for the journal. */
  readonly storagePersisted: Promise<boolean>;

  constructor(options: EngineOptions = {}) {
    this.#options = {
      snapshotEvery: 50,
      snapshotAfterMs: 120_000,
      timeoutMs: 60_000,
      startupLimitMs: 300_000,
      respawn: true,
      ...options,
    };
    // The default journal is opened once this instance's id is claimed (`#startJournal`).
    this.#journal = options.journal === false || options.journal === undefined ? null : options.journal;
    this.storagePersisted =
      options.journal === undefined ? requestPersistentStorage() : Promise.resolve(false);
    this.#up = this.#spawn().then(async (hello) => {
      this.#startup.enter("journal");
      await this.#startJournal();
      this.#startup.enter("ready");
      return hello;
    });
    // Callers see a failed start through `ready` and `call`; nothing else must report it.
    this.#up.catch(() => undefined);
  }

  /** Resolves when the engine is up (and restored, after a crash). */
  get ready(): Promise<Hello> {
    return this.#up;
  }

  /** How far the engine's startup (or its restart after a crash) got; see `StartupPhase`. */
  get startup(): StartupStatus {
    return this.#startup.status;
  }

  /** A journal from a previous page is waiting for `restoreFromJournal()` or `discardJournal()`. */
  get hasPreviousJournal(): boolean {
    return this.#leftover !== null;
  }

  /** The id this engine's default journal is kept under, once claimed (`null` before, or without one). */
  get instanceId(): string | null {
    return this.#claim?.id ?? null;
  }

  /** The renderer's GPU connection as last reported (`null` before a canvas is attached). */
  get gpu(): GpuStatus | null {
    return this.#gpu;
  }

  /** The startup status changed (a new phase, a restart, a failure). */
  onStartup(l: Listener<StartupStatus>): () => void {
    return this.#startup.subscribe(l);
  }
  onDelta(l: Listener<StateDelta>): () => void {
    return on(this.#deltas, l);
  }
  onCrash(l: Listener<CrashEvent>): () => void {
    return on(this.#crashListeners, l);
  }
  onRecovered(l: Listener<RecoveredEvent>): () => void {
    return on(this.#recovered, l);
  }
  onDeliver(l: Listener<DeliverEvent>): () => void {
    return on(this.#deliveries, l);
  }
  onLog(l: Listener<{ level: string; message: string }>): () => void {
    return on(this.#logs, l);
  }
  /** Renderer statistics, at most a few times a second while frames are drawn. */
  onFrame(l: Listener<FrameStats>): () => void {
    return on(this.#frames, l);
  }
  /** The renderer's GPU connection changed (connecting, ready, lost, failed). */
  onGpu(l: Listener<GpuStatus>): () => void {
    return on(this.#gpus, l);
  }

  /** The camera of the 3D view moved; at most once per frame. */
  onCamera3d(l: Listener<Camera3dInfo>): () => void {
    return on(this.#cameras, l);
  }
  /** The worker starts something that may take long, gets on with it, or is done (`null`). */
  onLoading(l: Listener<Loading | null>): () => void {
    return on(this.#loadings, l);
  }

  /**
   * Stops what the engine is doing, when it can be stopped (`stop` of what {@link onLoading} tells): the drawing
   * is as it was before, and its request is refused with the code `cancelled`. Tells whether it could.
   *
   * The worker reads no messages while it works, so it looks into memory that both share. Where a page has none
   * (it is not cross-origin isolated), nothing can be stopped.
   */
  stop(): boolean {
    const number = this.#loading?.stop;
    if (number === undefined || this.#stopFlag === null) return false;
    Atomics.store(this.#stopFlag, 0, number);
    return true;
  }

  /** Send a request; resolves with its result or rejects with `EngineError`/`EngineCrashed`. */
  async call<M extends Method>(method: M, ...args: CallArgs<M>): Promise<Reply<M>> {
    const [params, opts] = args;
    await this.#waitUp();
    const r = await this.#send(method, params, opts, this.#entryFor(method, params, opts?.bytes));
    return { ...r, value: r.value as ResultOf<M> };
  }

  /** Send a request of the added methods (fonts, virtual filesystem); typed by `ExtResults`. */
  async ext<M extends ExtMethod>(method: M, ...args: ExtCallArgs<M>): Promise<ExtReply<M>> {
    const [params, opts] = args;
    await this.#waitUp();
    const r = await this.#send(method, params, opts, this.#entryFor(method, params, opts?.bytes));
    return { ...r, value: r.value as ExtResults[M] };
  }

  /** Transfer the drawing canvas to the engine (once per worker; after a crash, a new one). */
  attachCanvas(canvas: OffscreenCanvas, options: CanvasOptions | undefined = this.#options.canvas): void {
    const message: { type: "canvas"; canvas: OffscreenCanvas; gpu?: string; msaa?: number } = {
      type: "canvas",
      canvas,
    };
    if (options?.gpu !== undefined) message.gpu = options.gpu;
    if (options?.msaa !== undefined) message.msaa = options.msaa;
    this.#worker?.postMessage(message, [canvas]);
  }

  /**
   * Show a picture of the 3D view, made elsewhere, in place of the model, under the selection. `turn`: that of
   * the camera it was made from (`Camera3dInfo.turn`). The engine takes the picture and closes it; one of
   * anything but what the view shows now is not shown.
   */
  showPicture(image: ImageBitmap, turn: number): void {
    if (this.#worker) this.#worker.postMessage({ type: "picture", image, turn }, [image]);
    else image.close();
  }

  /** Stop the engine for good. */
  terminate(): void {
    this.#closed = true;
    this.#exporter?.terminate();
    this.#kill(new EngineCrashed("terminated", "The engine was shut down."));
    this.#journal?.close();
    this.#claim?.release();
  }

  // ---------------- typed helpers ----------------

  newDrawing(metric = false) {
    return this.call("doc.new", { metric });
  }
  /** Open a drawing; `bytes` is transferred (detached in the caller afterwards). */
  open(bytes: ArrayBuffer, name: string, signal?: AbortSignal) {
    return this.call("doc.open", { name, restore: false }, signal ? { bytes, signal } : { bytes });
  }
  /** Save the active drawing; the file is `reply.bytes`. */
  save(params: Extract<Request, { method: "doc.save" }>["params"] = { binary: false }) {
    return this.call("doc.save", params);
  }
  execute(id: string, params: JsonValue = null) {
    return this.call("cmd.execute", { id, params });
  }
  start(name: string) {
    return this.call("cmd.start", { name });
  }
  commandLine(text: string) {
    return this.call("cmd.line", { text });
  }
  cancel() {
    return this.call("cmd.cancel");
  }
  commands() {
    return this.call("registry.commands");
  }
  /** The engine's version; its delta carries what changed since the last one. */
  hello() {
    return this.call("engine.hello");
  }

  /** The fonts text styles can use (`registry.fonts`). */
  fontList() {
    return this.ext("registry.fonts");
  }
  /**
   * Register a TrueType/OpenType font for every drawing (`fonts.register`); `bytes` is transferred.
   * The open drawings are redrawn with it.
   */
  registerFont(name: string, bytes: ArrayBuffer, options: RegisterFontOptions = {}) {
    const aliases = [...(options.aliases ?? [])];
    return this.#waitUp().then(() => {
      let entry: JournalEntry | undefined;
      if (this.#journaling && !this.#recovering) {
        entry =
          options.url !== undefined
            ? { kind: "font", name, aliases, url: options.url }
            : { kind: "font", name, aliases, bytes: bytes.slice(0) };
      }
      // The export worker registers the same fonts (from the URL again, else from a copy).
      const record: ExportFont =
        options.url !== undefined
          ? { name, aliases, url: options.url }
          : { name, aliases, bytes: bytes.slice(0) };
      return this.#send("fonts.register", { name, aliases }, { bytes }, entry).then((r) => {
        this.#fonts.set(name, record);
        return { ...r, value: r.value as ExtResults["fonts.register"] };
      });
    });
  }
  /** What the open drawings' text needs that no registered font provides (`fonts.needs`). */
  fontNeeds() {
    return this.ext("fonts.needs");
  }
  /** Mount a file in the engine's virtual filesystem; `bytes` is transferred. */
  vfsPut(path: string, bytes: ArrayBuffer) {
    return this.ext("vfs.put", { path }, { bytes });
  }
  /** A mounted file: its contents are `reply.bytes`. */
  vfsGet(path: string) {
    return this.ext("vfs.get", { path });
  }
  vfsList(dir?: string, recursive = false) {
    return this.ext("vfs.list", dir === undefined ? { recursive } : { dir, recursive });
  }
  /** Remove a file, or a folder with everything in it. */
  vfsRemove(path: string) {
    return this.ext("vfs.remove", { path });
  }
  vfsMkdir(path: string) {
    return this.ext("vfs.mkdir", { path });
  }
  /**
   * Remove a file or folder once nothing needs it: after the next snapshot of the journal, because until then
   * a recovery would run the commands that read it again.
   */
  releaseFile(path: string): void {
    this.#released.push(path);
    if (!this.#journaling) this.#removeReleased();
  }

  #removeReleased(): void {
    for (const path of this.#released.splice(0)) {
      this.vfsRemove(path).catch(() => undefined);
    }
  }

  /**
   * Export the active drawing as DXF, SVG, PDF or PNG (see `ExportOptions`). The file is made in the export
   * worker (a second engine instance), so the editing engine stays responsive however long it takes: only
   * the snapshot of the drawing is written here. `onProgress` follows the phases; aborting `signal` stops
   * the export worker at once. Rejects with `ExportError`.
   */
  exportDrawing(
    options: ExportOptions,
    onProgress?: (p: ExportProgress) => void,
    signal?: AbortSignal,
  ): Promise<ExportResult> {
    if (this.#closed) return Promise.reject(new ExportError("aborted", "The engine was shut down."));
    // The export worker itself starts on the first export. (The exporter's few kilobytes stay in this chunk: a
    // lazily loaded one costs more in total, as the modules it shares with this one become a chunk of their own.)
    this.#exporter ??= new DrawingExporter(this.#exportSource(), {
      ...(this.#options.workerUrl !== undefined ? { workerUrl: this.#options.workerUrl } : {}),
      ...(this.#options.wasmUrl !== undefined ? { wasmUrl: this.#options.wasmUrl } : {}),
    });
    return this.#exporter.exportDrawing(options, onProgress, signal);
  }

  /**
   * A print-ready PDF of the active drawing (see `printDrawing`), made in the export worker like any export:
   * sized to the page setup with `options` overriding it, printed at 100 %. The file and the paper it is
   * sized to are for the browser's print dialog. Rejects with `ExportError`.
   */
  printDrawing(
    options: PrintOptions = {},
    onProgress?: (p: ExportProgress) => void,
    signal?: AbortSignal,
  ): Promise<PrintResult> {
    return printWith(this, options, onProgress, signal);
  }

  #exportSource(): ExportSource {
    const active = () => this.#docs.find((d) => d.index === this.#activeDoc);
    return {
      snapshot: () => this.call("doc.snapshot"),
      view: async () => (await this.call("view.get")).value,
      get currentLayout() {
        const doc = active();
        return doc === undefined ? undefined : doc.layout;
      },
      get currentTitle() {
        return active()?.title;
      },
      fonts: () => [...this.#fonts.values()],
    };
  }

  /** Test builds only: trap the engine on purpose. */
  crashForTest(): Promise<unknown> {
    return this.call("debug.crash").catch((e: unknown) => e);
  }

  /** Restore the drawings a previous page's journal kept (a crashed tab). */
  async restoreFromJournal(): Promise<RecoveredEvent> {
    const contents = this.#leftover;
    this.#leftover = null;
    await this.#up;
    const ev = contents ? await this.#restore(contents) : { replayed: 0, skipped: [], needsCanvas: false };
    await this.#takeSnapshot();
    this.#journaling = this.#journal !== null;
    return ev;
  }

  /** Forget a previous page's journal and start journaling this session. */
  async discardJournal(): Promise<void> {
    this.#leftover = null;
    await this.#journal?.clear();
    this.#journaling = this.#journal !== null;
  }

  // ---------------- requests ----------------

  /** Wait for the engine; a crash during a restart starts another restart: wait for that one. */
  async #waitUp(): Promise<void> {
    let up = this.#up;
    for (;;) {
      try {
        await up;
        return;
      } catch (e) {
        if (up === this.#up) throw e;
        up = this.#up;
      }
    }
  }

  /**
   * What the journal records for a request once it succeeds (copies of transferred files are made
   * here, before the transfer detaches them). `undefined`: nothing.
   */
  #entryFor(method: AnyMethod, params: unknown, bytes: ArrayBuffer | undefined): JournalEntry | undefined {
    if (!this.#journaling || this.#recovering) return undefined;
    const p = (params ?? {}) as { name?: string; title?: string; path?: string; aliases?: string[] };
    switch (method) {
      case "doc.open": {
        if (!bytes || p.name === undefined) return undefined;
        const entry: JournalEntry = { kind: "open", name: p.name, bytes: bytes.slice(0) };
        if (p.title !== undefined) entry.title = p.title;
        return entry;
      }
      case "fonts.register":
        return bytes && p.name !== undefined
          ? { kind: "font", name: p.name, aliases: [...(p.aliases ?? [])], bytes: bytes.slice(0) }
          : undefined;
      case "vfs.put":
        return bytes && p.path !== undefined
          ? { kind: "vfsPut", path: p.path, bytes: bytes.slice(0) }
          : undefined;
      case "vfs.remove":
        return p.path !== undefined ? { kind: "vfsRemove", path: p.path } : undefined;
      case "vfs.mkdir":
        return p.path !== undefined ? { kind: "vfsMkdir", path: p.path } : undefined;
      default:
        return undefined;
    }
  }

  #send(
    method: AnyMethod,
    params: unknown,
    opts?: CallOptions,
    entry?: JournalEntry,
  ): Promise<{ value: unknown; delta: StateDelta; bytes?: ArrayBuffer }> {
    const worker = this.#worker;
    if (this.#closed || !worker)
      return Promise.reject(new EngineCrashed("terminated", "The engine is not running."));
    const id = this.#nextId++;
    const message: Record<string, unknown> = { id, method };
    if (params !== undefined) message.params = params;
    if (opts?.bytes) message.bytes = opts.bytes;
    return new Promise((resolve, reject) => {
      const onAbort = () => reject(new RequestAborted(`${method} was aborted`));
      if (opts?.signal) {
        if (opts.signal.aborted) {
          onAbort();
          return;
        }
        opts.signal.addEventListener("abort", onAbort, { once: true });
      }
      this.#pending.set(id, {
        method,
        reject: (e) => {
          opts?.signal?.removeEventListener("abort", onAbort);
          reject(e);
        },
        resolve: ({ response, bytes }) => {
          opts?.signal?.removeEventListener("abort", onAbort);
          if (response.err) {
            reject(new EngineError(response.err, response.delta));
            return;
          }
          // The journal keeps what the request changed outside the drawings' own records.
          if (entry && !this.#recovering) this.#append(entry);
          const reply: { value: unknown; delta: StateDelta; bytes?: ArrayBuffer } = {
            value: resultValue(response.ok),
            delta: response.delta,
          };
          if (bytes) reply.bytes = bytes;
          resolve(reply);
        },
      });
      try {
        worker.postMessage(message, opts?.bytes ? [opts.bytes] : []);
      } catch (e) {
        this.#pending.delete(id);
        reject(e instanceof Error ? e : new Error(String(e)));
        return;
      }
      if (this.#pending.size === 1) this.#armWatchdog();
    });
  }

  // ---------------- worker lifecycle ----------------

  #spawn(): Promise<Hello> {
    // The default worker is written as `new Worker(new URL(<literal>, import.meta.url), {...})` on
    // purpose: bundlers (Vite, Rolldown) only recognise that exact shape, and then emit the worker as
    // its own same-origin module file (with the wasm next to it) in development, app and library builds.
    const custom = this.#options.workerUrl;
    const worker =
      custom === undefined
        ? new Worker(new URL("./worker.ts", import.meta.url), { type: "module", name: "bidcad-engine" })
        : new Worker(custom, { type: "module", name: "bidcad-engine" });
    this.#worker = worker;
    this.#gpu = null;
    this.#working = false;
    this.#startup.begin();
    return new Promise<Hello>((resolve, reject) => {
      // The deadline is the longest silence, not the whole startup: each phase or heartbeat the worker
      // reports (see `worker.ts`) starts it again, so a slow start on a busy machine is not mistaken for a
      // hang. The whole startup is still bounded (`startupLimitMs`).
      const limit = Date.now() + this.#options.startupLimitMs;
      const arm = () => {
        this.#clearStartupTimer();
        const wait = Math.max(0, Math.min(this.#options.timeoutMs, limit - Date.now()));
        this.#startupTimer = setTimeout(() => {
          this.#startupTimer = null;
          reject(new EngineCrashed("startup", "The engine did not start."));
          this.#crash(worker, "startup", "The engine did not start in time.");
        }, wait);
      };
      arm();
      worker.onmessage = (e: MessageEvent) => {
        const data: unknown = e.data;
        if (isBootMessage(data)) {
          if (worker !== this.#worker) return;
          this.#startup.enter(data.phase);
          arm();
          return;
        }
        if (isMessage(data) && data.type === "ready") {
          this.#clearStartupTimer();
          if (data.protocolVersion !== PROTOCOL_VERSION) {
            const err = new ProtocolMismatch(PROTOCOL_VERSION, data.protocolVersion);
            this.#closed = true;
            worker.terminate();
            this.#startup.fail();
            reject(err);
            return;
          }
          this.#hello = {
            protocolVersion: data.protocolVersion,
            engineVersion: data.engineVersion,
            testHooks: data.testHooks,
          };
          worker.onmessage = (ev: MessageEvent) => this.#onMessage(worker, ev.data);
          resolve(this.#hello);
          return;
        }
        if (isMessage(data) && data.type === "crash") {
          this.#clearStartupTimer();
          reject(new EngineCrashed("startup", data.message));
          this.#crash(worker, "panic", data.message);
        }
      };
      worker.onerror = (e: ErrorEvent) => {
        this.#clearStartupTimer();
        reject(new EngineCrashed("startup", e.message || "The engine worker failed to load."));
        this.#crash(worker, "error", e.message || "worker error");
      };
      worker.onmessageerror = () =>
        this.#crash(worker, "messageerror", "A message from the engine could not be read.");
      const init: { type: "init"; wasmUrl?: string; stop?: SharedArrayBuffer } = { type: "init" };
      if (this.#options.wasmUrl !== undefined) init.wasmUrl = String(this.#options.wasmUrl);
      const shared = globalThis.crossOriginIsolated === true && typeof SharedArrayBuffer === "function";
      this.#stopFlag = shared ? new Int32Array(new SharedArrayBuffer(4)) : null;
      if (this.#stopFlag !== null) init.stop = this.#stopFlag.buffer;
      worker.postMessage(init);
    });
  }

  #clearStartupTimer(): void {
    if (this.#startupTimer !== null) clearTimeout(this.#startupTimer);
    this.#startupTimer = null;
  }

  #onMessage(worker: Worker, data: unknown): void {
    if (worker !== this.#worker || !isMessage(data)) return;
    switch (data.type) {
      case "response": {
        const p = this.#pending.get(data.id);
        this.#pending.delete(data.id);
        this.#working = false;
        this.#armWatchdog();
        const response: Response = {
          id: data.id,
          delta: data.delta,
          ...(data.ok ? { ok: data.ok } : {}),
          ...(data.err ? { err: data.err } : {}),
        };
        this.#afterResponse(p?.method, response);
        if (p) p.resolve(data.bytes ? { response, bytes: data.bytes } : { response });
        break;
      }
      case "delta":
        this.#applyDelta(data.delta);
        break;
      case "deliver":
        if (data.bytes) emit(this.#deliveries, { name: data.name, mime: data.mime, bytes: data.bytes });
        break;
      case "crash":
        this.#crash(worker, "panic", data.message);
        break;
      case "log":
        emit(this.#logs, { level: data.level, message: data.message });
        break;
      case "frame":
        emit(this.#frames, frameStats(data));
        break;
      case "camera3d":
        emit(this.#cameras, camera3d(data));
        break;
      case "loading":
        this.#loading = data.loading;
        emit(this.#loadings, data.loading);
        break;
      case "gpu": {
        const status = gpuStatus(data);
        this.#gpu = status;
        emit(this.#gpus, status);
        break;
      }
      case "working":
        this.#working = true;
        break;
      case "ready":
        break;
    }
    // An engine that tells something has not stopped, however long the answer waits behind its work.
    if (data.type !== "response") this.#armWatchdog();
  }

  /**
   * The watchdog watches the oldest pending request (the one the worker is running). Only a worker with a
   * card that said nothing of a picture or of long work must answer a cheap request soon: a first picture
   * waits for its shaders, and a drawing processor or a crowded one takes seconds for every picture.
   */
  #armWatchdog(): void {
    if (this.#watchdog) clearTimeout(this.#watchdog);
    this.#watchdog = null;
    const head = this.#pending.values().next();
    const worker = this.#worker;
    if (head.done || !worker) return;
    const { timeoutMs } = this.#options;
    const card = this.#gpu?.state === "ready" && !SOFTWARE.test(this.#gpu.adapter ?? "");
    const patient = this.#working || !card || LONG.has(head.value.method);
    this.#watchdog = setTimeout(
      () => this.#crash(worker, "watchdog", `The engine did not answer ${head.value.method} in time.`),
      patient ? timeoutMs : Math.min(timeoutMs, CHEAP_MS),
    );
  }

  #applyDelta(delta: StateDelta): void {
    // What exports need to know: the active drawing, its title and the layout it shows.
    if (delta.docs !== undefined) this.#docs = delta.docs;
    if (delta.activeDoc !== undefined) this.#activeDoc = delta.activeDoc;
    emit(this.#deltas, delta);
  }

  #afterResponse(method: AnyMethod | undefined, response: Response): void {
    this.#applyDelta(response.delta);
    if (this.#recovering || !this.#journaling) return;
    for (const record of response.delta.committed) {
      this.#append({ kind: "committed", record });
    }
    if (method === "settings.set" && !response.err) {
      // Settings set outside a command are journaled as such.
      const settings = response.ok?.kind === "settings" ? response.ok.value : null;
      if (settings)
        this.#append({
          kind: "settings",
          values: settings.all,
          ...(settings.theme ? { theme: settings.theme } : {}),
        });
    }
    const n = response.delta.committed.length;
    if (n > 0) {
      this.#opsSinceSnapshot += n;
      this.#firstUnsnapshotted ??= Date.now();
    }
    const hinted = response.delta.committed.some((c: Committed) => c.snapshot);
    const due =
      this.#opsSinceSnapshot >= this.#options.snapshotEvery ||
      (this.#firstUnsnapshotted !== null &&
        Date.now() - this.#firstUnsnapshotted >= this.#options.snapshotAfterMs);
    if ((hinted || due || method === "doc.save") && !this.#snapshotting) void this.#takeSnapshot();
  }

  #append(entry: JournalEntry): void {
    const journal = this.#journal;
    if (!journal) return;
    const seq = ++this.#seq;
    this.#journalChain = this.#journalChain.then(() => journal.append(seq, entry)).catch(() => undefined);
  }

  /** Snapshot every open drawing and drop the journal entries it covers. */
  async #takeSnapshot(): Promise<void> {
    const journal = this.#journal;
    if (!journal || this.#snapshotting) return;
    this.#snapshotting = true;
    try {
      const reply = await this.#send("doc.snapshot", undefined);
      const value = reply.value as ResultOf<"doc.snapshot">;
      // Every response before the snapshot's has been journaled by now (answers arrive in order).
      const at = this.#seq;
      const data = reply.bytes ?? new ArrayBuffer(0);
      const snap: JournalSnapshot = {
        at,
        time: Date.now(),
        active: value.active,
        docs: value.docs.map((d) => ({
          name: d.name,
          title: d.title,
          dirty: d.dirty,
          bytes: data.slice(d.offset, d.offset + d.length),
          ...(d.path !== undefined ? { path: d.path } : {}),
        })),
      };
      this.#journalChain = this.#journalChain.then(() => journal.writeSnapshot(snap)).catch(() => undefined);
      await this.#journalChain;
      this.#opsSinceSnapshot = 0;
      this.#firstUnsnapshotted = null;
      this.#removeReleased();
    } catch {
      // The next committed command tries again.
    } finally {
      this.#snapshotting = false;
    }
  }

  async #startJournal(): Promise<void> {
    this.#journalStarted = true;
    if (this.#options.journal === undefined && this.#journal === null && !this.#closed) {
      try {
        this.#claim = await claimInstance(this.#options.instanceId ?? defaultInstanceBase());
        if (this.#closed) {
          this.#claim.release();
          return;
        }
        this.#journal = indexedDbJournal(journalDatabaseName(this.#claim.id));
      } catch {
        return;
      }
    }
    const journal = this.#journal;
    if (!journal) return;
    let contents: JournalContents;
    try {
      contents = await journal.load();
    } catch {
      return;
    }
    this.#seq = [...contents.env, ...contents.entries].reduce(
      (m, e) => Math.max(m, e.seq),
      contents.snapshot?.at ?? 0,
    );
    const leftover = contents.snapshot !== null || contents.entries.length > 0 || contents.env.length > 0;
    if (leftover && this.#options.previousJournal !== "discard") {
      this.#leftover = contents;
      return;
    }
    if (leftover) await journal.clear();
    this.#journaling = true;
  }

  // ---------------- crashes and recovery ----------------

  #kill(error: EngineCrashed): void {
    if (this.#watchdog) clearTimeout(this.#watchdog);
    this.#watchdog = null;
    this.#clearStartupTimer();
    const pending = [...this.#pending.values()];
    this.#pending.clear();
    for (const p of pending) p.reject(error);
    this.#worker?.terminate();
    this.#worker = null;
  }

  #crash(worker: Worker, reason: CrashReason, message: string): void {
    if (worker !== this.#worker) return;
    const replaying = this.#replaying;
    if (replaying !== null) this.#replayCrashes.set(replaying, (this.#replayCrashes.get(replaying) ?? 0) + 1);
    this.#kill(new EngineCrashed(reason, message));
    // What it was doing died with it.
    this.#loading = null;
    emit(this.#loadings, null);
    const now = Date.now();
    this.#crashes = this.#crashes.filter((t) => now - t < RESPAWN_WINDOW_MS);
    this.#crashes.push(now);
    const respawning = this.#options.respawn && !this.#closed && this.#crashes.length <= MAX_RESPAWNS;
    emit(this.#crashListeners, { reason, message, respawning });
    if (!respawning) {
      this.#startup.fail();
      this.#closed = true;
      this.#up = Promise.reject(new EngineCrashed(reason, message));
      this.#up.catch(() => undefined);
      return;
    }
    this.#up = this.#respawn();
    this.#up.catch(() => undefined);
  }

  async #respawn(): Promise<Hello> {
    const hello = await this.#spawn();
    this.#startup.enter("journal");
    if (!this.#journalStarted) {
      // The first start failed before the journal was opened: open it now (nothing to restore). Its
      // canvas went to the worker that failed, so a new one is needed.
      await this.#startJournal();
      this.#startup.enter("ready");
      emit(this.#recovered, { replayed: 0, skipped: [], needsCanvas: true });
      return hello;
    }
    const journal = this.#journal;
    let ev: RecoveredEvent = { replayed: 0, skipped: [], needsCanvas: true };
    if (journal && this.#journaling) {
      await this.#journalChain;
      const contents = await journal.load();
      ev = { ...(await this.#restore(contents)), needsCanvas: true };
      await this.#takeSnapshot();
    }
    this.#startup.enter("ready");
    emit(this.#recovered, ev);
    return hello;
  }

  /**
   * Bring the (fresh) engine back: the environment (fonts, mounted files) first, so the drawings
   * find their xrefs and fonts; then the snapshot; then the entries after it, in order.
   */
  async #restore(contents: JournalContents): Promise<RecoveredEvent> {
    this.#recovering = true;
    const skipped: string[] = [];
    let replayed = 0;
    const replay = async (seq: number, entry: JournalEntry) => {
      if ((this.#replayCrashes.get(seq) ?? 0) >= 2) {
        skipped.push(entry.kind === "committed" ? nameOf(entry.record) : entry.kind);
        return;
      }
      this.#replaying = seq;
      await this.#replay(entry).catch((e: unknown) => {
        if (e instanceof EngineCrashed) throw e;
      });
      this.#replaying = null;
      replayed += 1;
    };
    try {
      for (const { seq, entry } of contents.env) await replay(seq, entry);
      const snap = contents.snapshot;
      if (snap) {
        // The fresh engine starts with an empty drawing; the snapshot replaces it.
        await this.#send("doc.close", { index: 0 }).catch(() => undefined);
        for (const d of snap.docs) {
          await this.#send(
            "doc.open",
            {
              name: d.name,
              title: d.title,
              restore: d.dirty,
              ...(d.path !== undefined ? { path: d.path } : {}),
            },
            { bytes: d.bytes.slice(0) },
          );
        }
        if (snap.active !== null && snap.docs.length > 0) {
          await this.#send("doc.activate", { index: snap.active }).catch(() => undefined);
        }
      }
      for (const { seq, entry } of contents.entries) {
        if (snap && seq <= snap.at) continue;
        await replay(seq, entry);
      }
    } finally {
      this.#recovering = false;
      this.#replaying = null;
    }
    return { replayed, skipped, needsCanvas: false };
  }

  async #replay(entry: JournalEntry): Promise<unknown> {
    switch (entry.kind) {
      case "open": {
        const params =
          entry.title !== undefined
            ? { name: entry.name, title: entry.title, restore: true }
            : { name: entry.name, restore: true };
        return this.#send("doc.open", params, { bytes: entry.bytes.slice(0) });
      }
      case "committed":
        return this.#send("journal.replay", { record: entry.record });
      case "settings":
        return this.#send(
          "settings.set",
          entry.theme ? { values: entry.values, theme: entry.theme } : { values: entry.values },
        );
      case "font": {
        let bytes = entry.bytes?.slice(0);
        if (!bytes && entry.url !== undefined) {
          // A bundled font is fetched again (from the HTTP cache, normally); offline it stays out.
          const r = await fetch(entry.url).catch(() => null);
          if (r?.ok) bytes = await r.arrayBuffer();
        }
        if (!bytes) return undefined;
        return this.#send("fonts.register", { name: entry.name, aliases: entry.aliases }, { bytes });
      }
      case "vfsPut":
        return this.#send("vfs.put", { path: entry.path }, { bytes: entry.bytes.slice(0) });
      case "vfsRemove":
        return this.#send("vfs.remove", { path: entry.path });
      case "vfsMkdir":
        return this.#send("vfs.mkdir", { path: entry.path });
    }
  }
}

function nameOf(c: Committed): string {
  return c.kind === "execute" ? c.id : c.name;
}

function resultValue(ok: ResultValue | undefined): unknown {
  if (!ok || ok.kind === "none") return undefined;
  return ok.value;
}

/**
 * The public surface of `EngineClient` as a structural type, so the UI can depend on it and tests can
 * substitute a fake (`@bidcad/engine-client/testing`).
 */
export type EngineApi = Pick<
  EngineClient,
  | "ready"
  | "startup"
  | "onStartup"
  | "hasPreviousJournal"
  | "instanceId"
  | "gpu"
  | "onDelta"
  | "onCrash"
  | "onRecovered"
  | "onDeliver"
  | "onLog"
  | "onFrame"
  | "onGpu"
  | "onCamera3d"
  | "onLoading"
  | "stop"
  | "call"
  | "ext"
  | "attachCanvas"
  | "showPicture"
  | "terminate"
  | "restoreFromJournal"
  | "discardJournal"
  | "newDrawing"
  | "open"
  | "save"
  | "execute"
  | "start"
  | "commandLine"
  | "cancel"
  | "commands"
  | "hello"
  | "fontList"
  | "registerFont"
  | "fontNeeds"
  | "vfsPut"
  | "vfsGet"
  | "vfsList"
  | "vfsRemove"
  | "vfsMkdir"
  | "releaseFile"
  | "exportDrawing"
>;

/** Start the engine worker. */
export function createEngine(options: EngineOptions = {}): EngineClient {
  return new EngineClient(options);
}

export type { ErrorInfo };
