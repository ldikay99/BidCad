// What the person started and is still being worked at: pictures, films, files. The page around the workbench reads
// it to know that somebody waits for this computer although nobody touches it (a render over night). Only finished
// work counts, so what hangs stands still here.

export type WorkKind = "picture" | "film" | "file";

export interface WorkInfo {
  kind: WorkKind;
  /** Pieces that are finished (parts of a picture, images of a film, pages), of those known by now. */
  done: number;
  of: number;
}

/** One piece of work, told by who does it. */
export interface Underway {
  /** So many more pieces are to be done. */
  plan(n: number): void;
  step(n?: number): void;
  end(): void;
}

let finished = 0;
const all = new Set<WorkInfo>();

export function underWay(kind: WorkKind): Underway {
  const w: WorkInfo = { kind, done: 0, of: 0 };
  all.add(w);
  return {
    plan(n) {
      w.of += n;
    },
    step(n = 1) {
      if (!all.has(w)) return;
      w.done += n;
      w.of = Math.max(w.of, w.done);
      finished += n;
    },
    end() {
      all.delete(w);
    },
  };
}

/** Pieces of work finished since the page was opened: it only grows, and only while work is really done. */
export const workDone = (): number => finished;

/** What is under way now. */
export const workUnderWay = (): readonly Readonly<WorkInfo>[] => [...all].map((w) => ({ ...w }));
