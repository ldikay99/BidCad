import type { RecentHandle } from "./recent/backend.ts";

/** A file the operating system asked the installed app to open: its handle, read permission granted. */
export type LaunchedFile = RecentHandle;

/**
 * Hands files that were launched with the app (the PWA file-handling `launchQueue`) to the workbench of
 * the standalone shell. Files that arrive before the workbench is ready wait here; the first subscriber
 * receives them. The shell owns the buffer, so the embeddable package itself never touches `launchQueue`.
 */
export interface LaunchBuffer {
  /** Adds launched files; they are delivered to the subscriber, or kept until there is one. */
  push(files: readonly LaunchedFile[]): void;
  /** Receives the waiting files now and every later push; returns the unsubscribe function. */
  subscribe(listener: (files: readonly LaunchedFile[]) => void): () => void;
}

export function createLaunchBuffer(): LaunchBuffer {
  let waiting: LaunchedFile[] = [];
  let listener: ((files: readonly LaunchedFile[]) => void) | null = null;
  return {
    push(files) {
      if (files.length === 0) return;
      if (listener === null) waiting.push(...files);
      else listener(files);
    },
    subscribe(next) {
      listener = next;
      if (waiting.length > 0) {
        const files = waiting;
        waiting = [];
        next(files);
      }
      return () => {
        if (listener === next) listener = null;
      };
    },
  };
}
