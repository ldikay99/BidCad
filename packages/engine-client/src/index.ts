// The main thread's only door to the engine: the worker client, its errors and the journal.
// Protocol types come from @bidcad/protocol (generated from Rust).
export type * from "@bidcad/protocol";
export { PROTOCOL_VERSION, RESULT_KINDS } from "@bidcad/protocol";
export {
  type CallArgs,
  type CallOptions,
  type CrashEvent,
  createEngine,
  type DeliverEvent,
  type EngineApi,
  EngineClient,
  type EngineOptions,
  type ParamsOf,
  type RecoveredEvent,
  type Reply,
} from "./client.ts";
export { type CrashReason, EngineCrashed, EngineError, ProtocolMismatch, RequestAborted } from "./errors.ts";
export {
  indexedDbJournal,
  type Journal,
  type JournalContents,
  type JournalEntry,
  type JournalSnapshot,
  type JournalSnapshotDoc,
  memoryJournal,
  requestPersistentStorage,
} from "./journal.ts";
