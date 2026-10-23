/**
 * Engine instance ids: what keeps the recovery journals of two engines apart (two workbenches
 * on one page, the same page in two tabs).
 *
 * An id is claimed for as long as its engine runs. The first engine asking for a base id gets it
 * as is; while that one runs, the next gets `base#2`, then `base#3`, and so on. A tab that crashed
 * holds nothing any more, so the same page loaded again gets the same id and finds the journal it
 * left. Claims are visible across tabs through the Web Locks API where the browser has it, and
 * within the page always.
 */

/** Most instances of one base id at once. */
export const MAX_INSTANCES = 64;

export interface InstanceClaim {
  readonly id: string;
  /** Give the id back (the engine stopped). Calling it again does nothing. */
  release(): void;
}

/** Ids claimed by engines of this page. */
const claimed = new Set<string>();
/** Ids this page gave back whose cross-tab lock is still being released. */
const releasing = new Map<string, Promise<unknown>>();

interface LockManagerLike {
  request(
    name: string,
    options: { ifAvailable: boolean },
    callback: (lock: unknown) => Promise<void> | void,
  ): Promise<unknown>;
}

function lockManager(): LockManagerLike | null {
  try {
    const locks = (globalThis.navigator as { locks?: LockManagerLike } | undefined)?.locks;
    return locks && typeof locks.request === "function" ? locks : null;
  } catch {
    return null;
  }
}

/** The default base id: one per standalone page (its path), stable across reloads. */
export function defaultInstanceBase(): string {
  try {
    const path = globalThis.location?.pathname;
    return path ? `page:${path}` : "default";
  } catch {
    return "default";
  }
}

/**
 * Hold the cross-tab lock of `id` if it is free. Resolves with a function that releases it (and
 * resolves once the lock is free again), or `null` when another holder has it.
 */
function tryLock(locks: LockManagerLike, id: string): Promise<(() => Promise<unknown>) | null> {
  return new Promise((resolve) => {
    let release: () => void = () => undefined;
    const held = new Promise<void>((r) => {
      release = r;
    });
    const request: Promise<unknown> = locks
      .request(`bidcad-instance:${id}`, { ifAvailable: true }, (lock) => {
        if (lock === null) {
          resolve(null);
          return;
        }
        resolve(() => {
          release();
          return request;
        });
        return held;
      })
      .catch(() => resolve(null));
  });
}

/** Claim the first free id of `base`, `base#2`, … (see the module comment). */
export async function claimInstance(base: string): Promise<InstanceClaim> {
  const locks = lockManager();
  for (let i = 1; i <= MAX_INSTANCES; i += 1) {
    const id = i === 1 ? base : `${base}#${i}`;
    if (claimed.has(id)) continue;
    claimed.add(id);
    let unlock: (() => Promise<unknown>) | null = () => Promise.resolve();
    if (locks) {
      // An engine of this page that just stopped may still be letting its lock go.
      await releasing.get(id)?.catch(() => undefined);
      unlock = await tryLock(locks, id);
      if (unlock === null) {
        claimed.delete(id);
        continue;
      }
    }
    let released = false;
    const free = unlock;
    return {
      id,
      release() {
        if (released) return;
        released = true;
        const done = free().finally(() => {
          if (releasing.get(id) === done) releasing.delete(id);
        });
        releasing.set(id, done);
        claimed.delete(id);
      },
    };
  }
  // Every id is taken: a private one (no journal of a previous page is found under it).
  const id = `${base}#${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
  claimed.add(id);
  return {
    id,
    release() {
      claimed.delete(id);
    },
  };
}
