import { createEngine } from "@bidcad/engine-client";
import { createContext, type ReactNode, useContext, useEffect, useRef, useState } from "react";
import { useStore } from "zustand";
import { type HostBridge, isLocalHost } from "../host/index.ts";
import { useLanguage } from "../i18n/index.ts";
import type { LaunchBuffer } from "../launch.ts";
import type { RecentEntry } from "../recent/model.ts";
import type { CursorState } from "./cursor.ts";
import { FileActions } from "./files.ts";
import { type EngineFactory, EngineSession } from "./session.ts";
import {
  isAutomated,
  needsStartupSetup,
  readVisited,
  registerFirstRunDecision,
  showsStartPageOnFirstRun,
  startupLocale,
  writeVisited,
} from "./startup.ts";
import type { EngineState } from "./store.ts";

interface WorkbenchEngine {
  session: EngineSession;
  files: FileActions;
}

const EngineContext = createContext<WorkbenchEngine | null>(null);

/** The real engine: a module worker running the wasm build, with the IndexedDB recovery journal. */
export const defaultEngineFactory: EngineFactory = () => createEngine();

export interface EngineProviderProps {
  host: HostBridge;
  /** Read once, when the workbench mounts. */
  factory?: EngineFactory | undefined;
  /** Files the installed app was launched with (standalone shell only). */
  launch?: LaunchBuffer | undefined;
  /**
   * The browser's locale, for the region of the first drawing's units (`en-GB` is metric). Default:
   * `navigator.language`; tests and hosts inject it.
   */
  browserLocale?: string | undefined;
  children: ReactNode;
}

/**
 * Gives one mounted workbench its own engine: created on mount, terminated on unmount, its deltas
 * mirrored into stores that belong to this workbench only (several workbenches on a page never share
 * state). The host bridge is read once too: remount (`key`) to switch hosts.
 */
export function EngineProvider({ host, factory, launch, browserLocale, children }: EngineProviderProps) {
  const [value] = useState<WorkbenchEngine>(() => {
    const session = new EngineSession(host, isLocalHost(host));
    return { session, files: new FileActions(session) };
  });
  const [create] = useState<EngineFactory>(() => factory ?? defaultEngineFactory);
  // The locale of the first drawing follows the interface language; the engine reads it when it is ready.
  const language = useLanguage();
  const locale = startupLocale(language, browserLocale ?? navigator.language);
  const localeRef = useRef(locale);
  useEffect(() => {
    localeRef.current = locale;
    // Every later New (Alt+N, the tab's +, the menus) takes the same region as the first drawing.
    value.files.locale = locale;
  }, [locale, value]);

  useEffect(() => {
    const { session, files } = value;
    let unsubscribe: (() => void) | null = null;
    let stopped = false;
    // What waits for the first-run decision (the tour's offer) is released when it is made.
    let decided: () => void = () => undefined;
    registerFirstRunDecision(
      session,
      new Promise<void>((resolve) => {
        decided = resolve;
      }),
    );
    /**
     * The very first visit starts on the Start page: the engine's own untouched first drawing is closed (see
     * `showsStartPageOnFirstRun`). Later visits, recent files, recovered work, embedding hosts and automation
     * keep the drawing.
     */
    const startOnTheStartPage = async () => {
      if (!session.localFiles || isAutomated()) return;
      const visited = readVisited();
      writeVisited();
      if (visited) return;
      await files.recent.load();
      const state = session.store.getState();
      const first = state.docs[0];
      const show = showsStartPageOnFirstRun({
        localFiles: session.localFiles,
        automated: false,
        visited,
        recentFiles: files.recent.store.getState().entries.length,
        recovered: state.previousJournal,
        docs: state.docs,
      });
      if (!stopped && show && first !== undefined) await files.close(first.index);
    };
    session.callbacks = {
      onDeliver: (event) => void files.deliver(event),
      onReady: () => {
        // The engine's first drawing is in inches (en-US); any other locale lets the engine set up that
        // untouched drawing in the units of the person's region (metric for es-ES).
        const startup = localeRef.current;
        const setup = needsStartupSetup(startup)
          ? session.executeCommand("new", { startup: true, locale: startup })
          : Promise.resolve();
        void setup
          .then(startOnTheStartPage)
          .catch(() => undefined)
          .then(decided);
        if (!session.localFiles) void files.loadFromHost();
        // Files the operating system launched the app with open once the engine can take them.
        else if (launch !== undefined)
          unsubscribe = launch.subscribe((handles) => void files.openLaunched(handles));
      },
    };
    if (session.localFiles) void files.recent.load();
    session.start(create);
    return () => {
      stopped = true;
      unsubscribe?.();
      session.stop();
    };
  }, [value, create, launch]);

  return <EngineContext value={value}>{children}</EngineContext>;
}

function useWorkbenchEngine(): WorkbenchEngine {
  const value = useContext(EngineContext);
  if (value === null) throw new Error("The engine hooks must be used inside <BidCadWorkbench>");
  return value;
}

/**
 * The recently used local files of this workbench (newest first), or `null` when its files are not local
 * (an embedding host keeps its own list).
 */
export function useRecentEntries(): readonly RecentEntry[] | null {
  const { session, files } = useWorkbenchEngine();
  const entries = useStore(files.recent.store, (s) => s.entries);
  return session.localFiles ? entries : null;
}

/** This workbench's engine session (actions and stores). */
export function useEngineSession(): EngineSession {
  return useWorkbenchEngine().session;
}

/** New / Open / Save / Save As / Close for this workbench. */
export function useFileActions(): FileActions {
  return useWorkbenchEngine().files;
}

/** A narrow selection of the engine mirror; re-renders only when the selected value changes. */
export function useEngineState<T>(selector: (state: EngineState) => T): T {
  return useStore(useWorkbenchEngine().session.store, selector);
}

/** The cursor position (pointer-rate updates): use only in the coordinate readout. */
export function useCursorState<T>(selector: (state: CursorState) => T): T {
  return useStore(useWorkbenchEngine().session.cursor, selector);
}
