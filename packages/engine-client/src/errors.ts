import type { ErrorCode, ErrorInfo, StateDelta } from "@bidcad/protocol";

/** A request the engine answered with an error (the engine itself is fine). */
export class EngineError extends Error {
  override readonly name = "EngineError";
  readonly code: ErrorCode;
  readonly command: string | null;
  /**
   * The engine's finer, stable reason, when it gives one: for a file that could not be opened (`code`
   * `io`) `file.empty`, `file.not-drawing`, `file.damaged`, `file.truncated`, `file.too-large`,
   * `file.unsupported-type`, `file.dwg-unreadable` or `file.svg-invalid`.
   */
  readonly reason: string | null;
  /** The delta that came with the error (already sent to `onDelta` listeners). */
  readonly delta: StateDelta | null;

  constructor(info: ErrorInfo, delta: StateDelta | null) {
    super(info.message);
    this.code = info.code;
    this.command = info.command;
    this.reason = info.reason ?? null;
    this.delta = delta;
  }
}

/** The worker died (trap, error, watchdog) before answering; the request may not have run. */
export class EngineCrashed extends Error {
  override readonly name = "EngineCrashed";
  readonly reason: CrashReason;

  constructor(reason: CrashReason, message: string) {
    super(message);
    this.reason = reason;
  }
}

/** The caller gave up on the request (its `AbortSignal`); its delta is still applied. */
export class RequestAborted extends Error {
  override readonly name = "RequestAborted";
}

/** The worker speaks another protocol version (a cached page with a newer engine). */
export class ProtocolMismatch extends Error {
  override readonly name = "ProtocolMismatch";
  readonly expected: number;
  readonly actual: number;

  constructor(expected: number, actual: number) {
    super(`The engine was updated (protocol ${actual}, this page speaks ${expected}): reload the page.`);
    this.expected = expected;
    this.actual = actual;
  }
}

export type CrashReason = "error" | "messageerror" | "panic" | "watchdog" | "terminated" | "startup";
