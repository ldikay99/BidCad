import { afterEach, expect, it, vi } from "vitest";
import { Aside } from "../src/aside.ts";

/** A place of the browser for files, of which each holds `most` bytes and says that it wrote the rest too. */
function disk(most: number) {
  const files = new Map<string, Uint8Array>();
  const handle = (name: string) => ({
    write(bytes: Uint8Array, { at }: { at: number }) {
      const now = files.get(name) ?? new Uint8Array();
      const next = new Uint8Array(Math.min(most, Math.max(now.length, at + bytes.length)));
      next.set(now);
      next.set(bytes.subarray(0, Math.max(0, most - at)), at);
      files.set(name, next);
      return bytes.length;
    },
    read(into: Uint8Array, { at }: { at: number }) {
      const some = (files.get(name) ?? new Uint8Array()).subarray(at, at + into.length);
      into.set(some);
      return some.length;
    },
    truncate: (n: number) => void files.set(name, (files.get(name) ?? new Uint8Array()).slice(0, n)),
    close: () => undefined,
  });
  vi.stubGlobal("navigator", {
    storage: {
      getDirectory: async () => ({
        async *values() {},
        getFileHandle: async (name: string) => ({ createSyncAccessHandle: async () => handle(name) }),
        removeEntry: async (name: string) => void files.delete(name),
      }),
    },
  });
  return files;
}

afterEach(() => vi.unstubAllGlobals());

const bytes = (from: number, n: number) => Uint8Array.from({ length: n }, (_, i) => (from + i) % 251);

it.each([1000, 70, 5])("gives back what was put aside, in a file that holds %i bytes", async (most) => {
  const files = disk(most);
  const a = await Aside.open();
  for (let i = 0; i < 200; i += 25) a.append(bytes(i, 25));
  expect(a.size).toBe(200);
  const b = await Aside.take(a.give());
  for (const [at, n] of [
    [0, 200],
    [60, 30],
    [74, 1],
    [190, 50],
  ] as const)
    expect(await b.read(at, n)).toEqual(bytes(at, Math.min(n, 200 - at)));
  await b.drop();
  expect(files.size).toBe(0);
});

it("does without a file where the browser gives none", async () => {
  vi.stubGlobal("navigator", {});
  const a = await Aside.open();
  a.append(bytes(0, 40));
  a.append(bytes(40, 40));
  expect(await a.read(30, 20)).toEqual(bytes(30, 20));
});
