import {
  type Committed,
  type ErrorInfo,
  type Hello,
  type JsonValue,
  type Method,
  PROTOCOL_VERSION,
  type Request,
  type Response,
  type ResultOf,
  type ResultValue,
  type StateDelta,
  type WorkerMessage,
} from "@bidcad/protocol";
import { type CrashReason, EngineCrashed, EngineError, ProtocolMismatch, RequestAborted } from "./errors.ts";
import {
  indexedDbJournal,
  type Journal,
  type JournalContents,
  type JournalEntry,
  type JournalSnapshot,
  requestPersistentStorage,
} from "./journal.ts";

/** The params a method takes (`undefined` when it takes none). */
export type ParamsOf<M extends Method> =
  Extract<Request, { method: M }> extends { params: infer P } ? P : undefined;

/** `call`'s arguments after the method: its params (required when it has any), then options. */
export type CallArgs<M extends Method> =
  ParamsOf<M> extends undefined
    ? [params?: undefined, options?: CallOptions]
    : [params: ParamsOf<M>, options?: CallOptions];

/** A successful answer: the result, the delta (already given to `onDelta` listeners) and any file. */
export interface Reply<M extends Method> {
  value: ResultOf<M>;
  delta: StateDelta;
  bytes?: ArrayBuffer;
}

export interface CallOptions {
  /** A file to send (`doc.open`); it is transferred, so the caller's buffer is detached afterwards. */
  bytes?: ArrayBuffer;
  /** Give up waiting (the request still runs in the engine; its delta is still applied). */
  signal?: AbortSignal;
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
  /** Snapshot after this many committed commands (default 50)… */
  snapshotEvery?: number;
  /** …or this many milliseconds after the first unsnapshotted one (default 120 000). */
  snapshotAfterMs?: number;
  /** Watchdog: longest silence while a request runs, ms (default 60 000; 15 000 for cheap calls). */
  timeoutMs?: number;
  /** Restart a crashed engine automatically (default true). */
  respawn?: boolean;
  /**
   * What to do with a journal a previous page left behind (a crashed tab): `"manual"` (default)
   * keeps it until `restoreFromJournal()` or `discardJournal()` is called; `"discard"` drops it.
   */
  previousJournal?: "manual" | "discard";
}

type Listener<T> = (e: T) => void;

interface Pending {
  method: Method;
  resolve: (r: { response: Response; bytes?: ArrayBuffer }) => void;
  reject: (e: Error) => void;
  budget: number;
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
  "journal.replay",
]);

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

/**
 * The engine worker as a typed client. Requests run in order; every answer carries a
 * `StateDelta`, which also goes to `onDelta` listeners (whether the request succeeded or not).
 */
export class EngineClient {
  readonly #options: Required<
    Pick<EngineOptions, "snapshotEvery" | "snapshotAfterMs" | "timeoutMs" | "respawn">
  > &
    EngineOptions;
  readonly #journal: Journal | null;
  #worker: Worker | null = null;
  #nextId = 1;
  readonly #pending = new Map<number, Pending>();
  #watchdog: ReturnType<typeof setTimeout> | null = null;
  #up: Promise<Hello>;
  #hello: Hello | null = null;
  #closed = false;
  #crashes: number[] = [];

  // Journal state.
  #seq = 0;
  #journaling = false;
  #recovering = false;
  #opsSinceSnapshot = 0;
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

  /** Whether the browser granted persistent storage for the journal. */
  readonly storagePersisted: Promise<boolean>;

  constructor(options: EngineOptions = {}) {
    this.#options = {
      snapshotEvery: 50,
      snapshotAfterMs: 120_000,
      timeoutMs: 60_000,
      respawn: true,
      ...options,
    };
    this.#journal = options.journal === false ? null : (options.journal ?? indexedDbJournal());
    this.storagePersisted =
      this.#journal && options.journal === undefined ? requestPersistentStorage() : Promise.resolve(false);
    this.#up = this.#spawn().then(async (hello) => {
      await this.#startJournal();
      return hello;
    });
    // Callers see a failed start through `ready` and `call`; nothing else must report it.
    this.#up.catch(() => undefined);
  }

  /** Resolves when the engine is up (and restored, after a crash). */
  get ready(): Promise<Hello> {
    return this.#up;
  }

  /** A journal from a previous page is waiting for `restoreFromJournal()` or `discardJournal()`. */
  get hasPreviousJournal(): boolean {
    return this.#leftover !== null;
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

  /** Send a request; resolves with its result or rejects with `EngineError`/`EngineCrashed`. */
  async call<M extends Method>(method: M, ...args: CallArgs<M>): Promise<Reply<M>> {
    const [params, opts] = args;
    // Wait for the engine; a crash during a restart starts another restart: wait for that one.
    let up = this.#up;
    for (;;) {
      try {
        await up;
        break;
      } catch (e) {
        if (up === this.#up) throw e;
        up = this.#up;
      }
    }
    return this.#send(method, params, opts);
  }

  /** Transfer the drawing canvas to the engine (once per worker; after a crash, a new one). */
  attachCanvas(canvas: OffscreenCanvas): void {
    this.#worker?.postMessage({ type: "canvas", canvas }, [canvas]);
  }

  /** Stop the engine for good. */
  terminate(): void {
    this.#closed = true;
    this.#kill(new EngineCrashed("terminated", "The engine was shut down."));
    this.#journal?.close();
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
    return new Promise<Hello>((resolve, reject) => {
      const startup = setTimeout(() => {
        reject(new EngineCrashed("startup", "The engine did not start."));
        this.#crash(worker, "startup", "The engine did not start in time.");
      }, this.#options.timeoutMs);
      worker.onmessage = (e: MessageEvent) => {
        const data: unknown = e.data;
        if (isMessage(data) && data.type === "ready") {
          clearTimeout(startup);
          if (data.protocolVersion !== PROTOCOL_VERSION) {
            const err = new ProtocolMismatch(PROTOCOL_VERSION, data.protocolVersion);
            this.#closed = true;
            worker.terminate();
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
          clearTimeout(startup);
          reject(new EngineCrashed("startup", data.message));
          this.#crash(worker, "panic", data.message);
        }
      };
      worker.onerror = (e: ErrorEvent) => {
        clearTimeout(startup);
        reject(new EngineCrashed("startup", e.message || "The engine worker failed to load."));
        this.#crash(worker, "error", e.message || "worker error");
      };
      worker.onmessageerror = () =>
        this.#crash(worker, "messageerror", "A message from the engine could not be read.");
      const init: { type: "init"; wasmUrl?: string } = { type: "init" };
      if (this.#options.wasmUrl !== undefined) init.wasmUrl = String(this.#options.wasmUrl);
      worker.postMessage(init);
    });
  }

  #onMessage(worker: Worker, data: unknown): void {
    if (worker !== this.#worker || !isMessage(data)) return;
    switch (data.type) {
      case "response": {
        const p = this.#pending.get(data.id);
        this.#pending.delete(data.id);
        this.#armWatchdog();
        const response: Response = {
          id: data.id,
          delta: data.delta,
          ...(data.ok ? { ok: data.ok } : {}),
          ...(data.err ? { err: data.err } : {}),
        };
        this.#afterResponse(p?.method, response, data.bytes);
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
      case "ready":
        break;
    }
  }

  #send<M extends Method>(method: M, params: unknown, opts?: CallOptions): Promise<Reply<M>> {
    const worker = this.#worker;
    if (this.#closed || !worker)
      return Promise.reject(new EngineCrashed("terminated", "The engine is not running."));
    const id = this.#nextId++;
    const message: Record<string, unknown> = { id, method };
    if (params !== undefined) message.params = params;
    // The journal keeps its own copy of an opened file: the original is transferred.
    let keep: ArrayBuffer | undefined;
    if (opts?.bytes) {
      if (method === "doc.open" && this.#journaling && !this.#recovering) keep = opts.bytes.slice(0);
      message.bytes = opts.bytes;
    }
    return new Promise<Reply<M>>((resolve, reject) => {
      const budget = LONG.has(method) ? this.#options.timeoutMs : Math.min(this.#options.timeoutMs, 15_000);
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
        budget,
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
          if (keep && response.ok?.kind === "opened") {
            const p = params as { name: string; title?: string };
            const entry: JournalEntry = { kind: "open", name: p.name, bytes: keep };
            if (p.title !== undefined) entry.title = p.title;
            this.#append(entry);
          }
          const reply: Reply<M> = { value: resultValue(response.ok) as ResultOf<M>, delta: response.delta };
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

  /** The watchdog watches the oldest pending request (the one the worker is running). */
  #armWatchdog(): void {
    if (this.#watchdog) clearTimeout(this.#watchdog);
    this.#watchdog = null;
    const head = this.#pending.values().next();
    if (head.done) return;
    const worker = this.#worker;
    this.#watchdog = setTimeout(() => {
      if (worker) this.#crash(worker, "watchdog", `The engine did not answer ${head.value.method} in time.`);
    }, head.value.budget);
  }

  #applyDelta(delta: StateDelta): void {
    emit(this.#deltas, delta);
  }

  #afterResponse(method: Method | undefined, response: Response, _bytes?: ArrayBuffer): void {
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
      // Every response before the snapshot's has been journaled by now (answers arrive in order).
      const at = this.#seq;
      const data = reply.bytes ?? new ArrayBuffer(0);
      const snap: JournalSnapshot = {
        at,
        time: Date.now(),
        active: reply.value.active,
        docs: reply.value.docs.map((d) => ({
          name: d.name,
          title: d.title,
          dirty: d.dirty,
          bytes: data.slice(d.offset, d.offset + d.length),
        })),
      };
      this.#journalChain = this.#journalChain.then(() => journal.writeSnapshot(snap)).catch(() => undefined);
      await this.#journalChain;
      this.#opsSinceSnapshot = 0;
      this.#firstUnsnapshotted = null;
    } catch {
      // The next committed command tries again.
    } finally {
      this.#snapshotting = false;
    }
  }

  async #startJournal(): Promise<void> {
    const journal = this.#journal;
    if (!journal) return;
    let contents: JournalContents;
    try {
      contents = await journal.load();
    } catch {
      return;
    }
    this.#seq = contents.entries.reduce((m, e) => Math.max(m, e.seq), contents.snapshot?.at ?? 0);
    const leftover = contents.snapshot !== null || contents.entries.length > 0;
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
    const now = Date.now();
    this.#crashes = this.#crashes.filter((t) => now - t < RESPAWN_WINDOW_MS);
    this.#crashes.push(now);
    const respawning = this.#options.respawn && !this.#closed && this.#crashes.length <= MAX_RESPAWNS;
    emit(this.#crashListeners, { reason, message, respawning });
    if (!respawning) {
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
    const journal = this.#journal;
    let ev: RecoveredEvent = { replayed: 0, skipped: [], needsCanvas: true };
    if (journal && this.#journaling) {
      await this.#journalChain;
      const contents = await journal.load();
      ev = { ...(await this.#restore(contents)), needsCanvas: true };
      await this.#takeSnapshot();
    }
    emit(this.#recovered, ev);
    return hello;
  }

  /** Load the snapshot into the (fresh) engine and replay the entries after it. */
  async #restore(contents: JournalContents): Promise<RecoveredEvent> {
    this.#recovering = true;
    const skipped: string[] = [];
    let replayed = 0;
    try {
      const snap = contents.snapshot;
      if (snap) {
        // The fresh engine starts with an empty drawing; the snapshot replaces it.
        await this.#send("doc.close", { index: 0 }).catch(() => undefined);
        for (const d of snap.docs) {
          await this.#send(
            "doc.open",
            { name: d.name, title: d.title, restore: d.dirty },
            { bytes: d.bytes.slice(0) },
          );
        }
        if (snap.active !== null && snap.docs.length > 0) {
          await this.#send("doc.activate", { index: snap.active }).catch(() => undefined);
        }
      }
      for (const { seq, entry } of contents.entries) {
        if (snap && seq <= snap.at) continue;
        if ((this.#replayCrashes.get(seq) ?? 0) >= 2) {
          skipped.push(entry.kind === "committed" ? nameOf(entry.record) : entry.kind);
          continue;
        }
        this.#replaying = seq;
        await this.#replay(entry).catch((e: unknown) => {
          if (e instanceof EngineCrashed) throw e;
        });
        this.#replaying = null;
        replayed += 1;
      }
    } finally {
      this.#recovering = false;
      this.#replaying = null;
    }
    return { replayed, skipped, needsCanvas: false };
  }

  #replay(entry: JournalEntry): Promise<unknown> {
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
  | "hasPreviousJournal"
  | "onDelta"
  | "onCrash"
  | "onRecovered"
  | "onDeliver"
  | "onLog"
  | "call"
  | "attachCanvas"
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
>;

/** Start the engine worker. */
export function createEngine(options: EngineOptions = {}): EngineClient {
  return new EngineClient(options);
}

export type { ErrorInfo };
