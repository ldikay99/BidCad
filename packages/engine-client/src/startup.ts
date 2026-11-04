/**
 * How far an engine's startup got. The phases, in order:
 *
 * - `worker`: the worker module is being fetched and evaluated;
 * - `wasm`: the worker runs and the wasm engine is being fetched, compiled and instantiated (the
 *   longest phase: the browser compiles the whole module, and on a busy machine it gets little CPU);
 * - `engine`: the wasm is instantiated and the engine (its first drawing) is being created;
 * - `journal`: the engine answered; the recovery journal is being opened (or, after a crash, the
 *   drawings are being restored from it);
 * - `ready`: requests are answered;
 * - `failed`: the engine could not start (or stopped for good).
 *
 * Every phase change is also a `performance.mark` named `bidcad-engine:<phase>` (with
 * `{ attempt, elapsedMs }` as its detail), and `ready` adds the measure `bidcad-engine:startup`, so a
 * slow start can be read from the browser's performance timeline.
 */
export type StartupPhase = "worker" | "wasm" | "engine" | "journal" | "ready" | "failed";

/** The phases the worker itself reports (it cannot see the others). */
export type BootPhase = Extract<StartupPhase, "wasm" | "engine">;

/**
 * A bootstrap message from the worker module, posted before the engine can talk. It belongs to the
 * worker bootstrap (as the `init` message the client posts does), not to the engine protocol.
 */
export interface BootMessage {
  type: "boot";
  phase: BootPhase;
  /** The worker's `performance.now()` when it entered the phase (ms since the worker started). */
  at: number;
}

export interface StartupStatus {
  phase: StartupPhase;
  /** 1 for the first start, then one more for each restart after a crash. */
  attempt: number;
  /** When this attempt began (`performance.now()` of the main thread). */
  startedAt: number;
  /** Ms after `startedAt` each phase of this attempt was entered. */
  timings: Partial<Record<StartupPhase, number>>;
}

const BOOT_PHASES: ReadonlySet<string> = new Set<BootPhase>(["wasm", "engine"]);

export function isBootMessage(data: unknown): data is BootMessage {
  if (typeof data !== "object" || data === null) return false;
  const m = data as { type?: unknown; phase?: unknown };
  return m.type === "boot" && typeof m.phase === "string" && BOOT_PHASES.has(m.phase);
}

/** The order of the phases; a status never goes back within one attempt. */
const ORDER: readonly StartupPhase[] = ["worker", "wasm", "engine", "journal", "ready"];

function now(): number {
  try {
    return performance.now();
  } catch {
    return Date.now();
  }
}

function mark(name: string, detail: unknown): void {
  try {
    performance.mark(name, { detail });
  } catch {
    // No performance timeline (or a full one): the status still works.
  }
}

/**
 * The startup status of one engine client. `begin` starts an attempt; `enter` moves it forward
 * (a phase earlier than the current one is ignored: messages of an attempt arrive in order, but a
 * late one must not move the status back); `fail` ends it.
 */
export class StartupTracker {
  #status: StartupStatus;
  readonly #listeners = new Set<(s: StartupStatus) => void>();

  constructor() {
    this.#status = { phase: "worker", attempt: 0, startedAt: now(), timings: {} };
  }

  get status(): StartupStatus {
    return this.#status;
  }

  subscribe(listener: (s: StartupStatus) => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  /** A new attempt (the first start or a restart) begins in the `worker` phase. */
  begin(): void {
    const startedAt = now();
    const attempt = this.#status.attempt + 1;
    this.#status = { phase: "worker", attempt, startedAt, timings: { worker: 0 } };
    mark("bidcad-engine:worker", { attempt, elapsedMs: 0 });
    this.#emit();
  }

  /** Move to `phase` (no-op when the attempt is already there or further, or has failed). */
  enter(phase: Exclude<StartupPhase, "failed" | "worker">): void {
    const s = this.#status;
    if (s.phase === "failed") return;
    if (ORDER.indexOf(phase) <= ORDER.indexOf(s.phase)) return;
    const elapsedMs = Math.max(0, now() - s.startedAt);
    this.#status = { ...s, phase, timings: { ...s.timings, [phase]: elapsedMs } };
    mark(`bidcad-engine:${phase}`, { attempt: s.attempt, elapsedMs });
    if (phase === "ready") {
      try {
        performance.measure("bidcad-engine:startup", {
          start: s.startedAt,
          end: s.startedAt + elapsedMs,
          detail: { attempt: s.attempt, timings: this.#status.timings },
        });
      } catch {
        // See `mark`.
      }
    }
    this.#emit();
  }

  fail(): void {
    const s = this.#status;
    if (s.phase === "failed") return;
    const elapsedMs = Math.max(0, now() - s.startedAt);
    this.#status = { ...s, phase: "failed", timings: { ...s.timings, failed: elapsedMs } };
    mark("bidcad-engine:failed", { attempt: s.attempt, elapsedMs });
    this.#emit();
  }

  #emit(): void {
    const s = this.#status;
    for (const l of [...this.#listeners]) {
      try {
        l(s);
      } catch {
        // A failing listener must not break startup.
      }
    }
  }
}
