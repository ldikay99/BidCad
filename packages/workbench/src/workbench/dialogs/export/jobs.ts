import { ExportError, type ExportOptions, type ExportPhase, type ExportResult } from "@bidcad/engine-client";
import { useStore } from "zustand";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { FileActions } from "../../../engine/files.ts";
import type { EngineSession } from "../../../engine/session.ts";
import { pushHistory } from "../../../engine/store.ts";
import { sizeText } from "./model.ts";

/**
 * The export of one workbench, wherever it was started (the Export dialog, Print, EXPORT typed at the
 * command line): the file is made in the export worker, so the dialog may close while it runs ("Run in
 * background") and the drawing stays editable; opening the dialog again shows its progress and Cancel.
 */
export interface ExportJob {
  name: string;
  phase: ExportPhase;
  fraction: number;
  controller: AbortController;
}

export interface ExportJobsState {
  running: ExportJob | null;
  /** Why the last export failed (shown in the dialog), until the next one starts. */
  error: string | null;
}

export type ExportJobsStore = StoreApi<ExportJobsState>;

const STORES = new WeakMap<EngineSession, ExportJobsStore>();

/** The export jobs of `session`'s workbench. */
export function exportJobs(session: EngineSession): ExportJobsStore {
  let store = STORES.get(session);
  if (store === undefined) {
    store = createStore<ExportJobsState>()(() => ({ running: null, error: null }));
    STORES.set(session, store);
  }
  return store;
}

export function useExportJobs<T>(session: EngineSession, select: (s: ExportJobsState) => T): T {
  return useStore(exportJobs(session), select);
}

/** The words the history and the dialog use (translated by the caller). */
export interface ExportTexts {
  exported: (name: string, size: string) => string;
  cancelled: (name: string) => string;
  failed: (name: string, why: string) => string;
}

/**
 * Export with `options` and download the file. Resolves with the result, or `null` when the export failed
 * or was cancelled (the history says which, the dialog shows why). Only one export runs at a time: a
 * second one waits in the export worker's queue but is not tracked here, so the dialog starts none while
 * one runs.
 */
export async function runExport(
  session: EngineSession,
  files: FileActions,
  options: ExportOptions,
  texts: ExportTexts,
): Promise<ExportResult | null> {
  const engine = session.engine;
  const store = exportJobs(session);
  const name = options.name ?? `Drawing.${options.format}`;
  if (engine === null) {
    store.setState({ error: texts.failed(name, "the engine is not running") });
    return null;
  }
  const controller = new AbortController();
  const job: ExportJob = { name, phase: "snapshot", fraction: 0, controller };
  store.setState({ running: job, error: null });
  try {
    const result = await engine.exportDrawing(
      options,
      (p) => {
        const current = store.getState().running;
        if (current?.controller === controller) {
          store.setState({ running: { ...current, phase: p.phase, fraction: p.fraction } });
        }
      },
      controller.signal,
    );
    files.downloadExport(result.blob, result.name);
    pushHistory(session.store, [
      { text: texts.exported(result.name, sizeText(result.blob.size)), kind: "engine" },
    ]);
    return result;
  } catch (e) {
    if (e instanceof ExportError && e.code === "aborted") {
      pushHistory(session.store, [{ text: texts.cancelled(name), kind: "engine" }]);
    } else {
      const why = e instanceof Error ? e.message : String(e);
      pushHistory(session.store, [{ text: texts.failed(name, why), kind: "error" }]);
      store.setState({ error: why });
    }
    return null;
  } finally {
    if (store.getState().running?.controller === controller) store.setState({ running: null });
  }
}

/** Stop the running export (the export worker is terminated at once). */
export function cancelExport(session: EngineSession): void {
  exportJobs(session).getState().running?.controller.abort();
}
