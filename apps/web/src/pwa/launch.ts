import type { LaunchBuffer, LaunchedFile } from "@bidcad/workbench/shell";

/** What the browser hands the `launchQueue` consumer: the files the operating system opened the app with. */
export interface LaunchParams {
  readonly files: readonly LaunchedFile[];
}

/** The `launchQueue` of an installed app (Chromium; absent elsewhere and in a normal tab). */
export interface LaunchQueueLike {
  setConsumer(consumer: (params: LaunchParams) => void): void;
}

/** A launched file BidCad can open: a DXF drawing, by its name. */
export function isDrawing(file: LaunchedFile): boolean {
  return /\.dxf$/i.test(file.name);
}

/**
 * Opening a .dxf from the operating system with the installed app (the manifest's `file_handlers`): the
 * files go to `buffer`, which the workbench drains once its engine is ready. Resolves `false` where the
 * browser has no `launchQueue`.
 */
export function consumeLaunchQueue(queue: LaunchQueueLike | undefined, buffer: LaunchBuffer): boolean {
  if (queue === undefined) return false;
  queue.setConsumer((params) => {
    buffer.push(params.files.filter(isDrawing));
  });
  return true;
}
