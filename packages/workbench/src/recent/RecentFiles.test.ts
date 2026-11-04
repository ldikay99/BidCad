import { describe, expect, it, vi } from "vitest";
import { memoryRecentBackend, type RecentBackend, type RecentHandle } from "./backend.ts";
import type { RecentEntry } from "./model.ts";
import { RecentFiles } from "./RecentFiles.ts";

interface FakeHandle extends RecentHandle {
  permission: PermissionState;
  /** What `requestPermission` answers. */
  grants: PermissionState;
  failure: string | null;
  same: Set<FakeHandle>;
}

function handle(name: string, extra: Partial<FakeHandle> = {}): FakeHandle {
  const h: FakeHandle = {
    kind: "file",
    name,
    permission: "granted",
    grants: "granted",
    failure: null,
    same: new Set(),
    getFile: async () => {
      if (h.failure !== null) throw new DOMException("gone", h.failure);
      return new File(["0\nEOF\n"], name);
    },
    isSameEntry: async (other) => h.same.has(other as unknown as FakeHandle),
    queryPermission: async () => h.permission,
    requestPermission: async () => {
      h.permission = h.grants;
      return h.permission;
    },
    ...extra,
  };
  return h;
}

const names = (recent: RecentFiles) => recent.store.getState().entries.map((e) => e.name);

describe("RecentFiles", () => {
  it("remembers opened and saved files, newest first, and persists the list", async () => {
    const backend = memoryRecentBackend();
    const recent = new RecentFiles(backend);
    await recent.note("a.dxf", "opened", handle("a.dxf"));
    await recent.note("b.dxf", "saved");
    expect(names(recent)).toEqual(["b.dxf", "a.dxf"]);
    const [b, a] = recent.store.getState().entries;
    expect(b).toMatchObject({ name: "b.dxf", handle: false, savedAt: expect.any(Number) });
    expect(a).toMatchObject({ name: "a.dxf", handle: true, savedAt: null });
    expect((await backend.readEntries()).map((e) => e.name)).toEqual(["b.dxf", "a.dxf"]);
    expect(await backend.handleIds()).toEqual([a?.id]);

    const later = new RecentFiles(backend);
    await later.load();
    expect(names(later)).toEqual(["b.dxf", "a.dxf"]);
    expect(later.store.getState().loaded).toBe(true);
  });

  it("lists a file once when it is opened again, and tells apart two files of one name by their handles", async () => {
    const recent = new RecentFiles(memoryRecentBackend());
    const first = handle("plan.dxf");
    const sameFile = handle("plan.dxf");
    first.same.add(sameFile);
    sameFile.same.add(first);
    await recent.note("plan.dxf", "opened", first);
    await recent.note("plan.dxf", "opened", sameFile);
    expect(names(recent)).toEqual(["plan.dxf"]);
    await recent.note("plan.dxf", "opened", handle("plan.dxf"));
    expect(names(recent)).toEqual(["plan.dxf", "plan.dxf"]);
  });

  it("keeps a name without a handle when the backend cannot store it", async () => {
    const backend: RecentBackend = { ...memoryRecentBackend(), putHandle: async () => false };
    const recent = new RecentFiles(backend);
    await recent.note("a.dxf", "opened", handle("a.dxf"));
    expect(recent.store.getState().entries[0]).toMatchObject({ name: "a.dxf", handle: false });
  });

  it("serializes quick events so none is lost", async () => {
    const recent = new RecentFiles(memoryRecentBackend());
    await Promise.all(["a", "b", "c", "d"].map((n) => recent.note(`${n}.dxf`, "opened")));
    expect(names(recent).sort()).toEqual(["a.dxf", "b.dxf", "c.dxf", "d.dxf"]);
  });

  it("lists files in the order they were opened even when the clock does not move", async () => {
    const now = vi.spyOn(Date, "now").mockReturnValue(1_000);
    try {
      const recent = new RecentFiles(memoryRecentBackend());
      await recent.note("a.dxf", "opened");
      await recent.note("b.dxf", "opened");
      await recent.note("a.dxf", "opened");
      expect(names(recent)).toEqual(["a.dxf", "b.dxf"]);
      await recent.note("c.dxf", "opened");
      expect(names(recent)).toEqual(["c.dxf", "a.dxf", "b.dxf"]);
    } finally {
      now.mockRestore();
    }
  });

  it("keeps the order the files were opened in when an earlier one is slower to store", async () => {
    const backend = memoryRecentBackend();
    const slow = new Promise<void>((resolve) => setTimeout(resolve, 20));
    const recent = new RecentFiles({
      ...backend,
      putHandle: async (id, h) => {
        // The first file's handle takes the longest to reach IndexedDB.
        if (h.name === "a.dxf") await slow;
        return backend.putHandle(id, h);
      },
    });
    // The three opens are requested one right after the other (as Open with several files does).
    await Promise.all([
      recent.note("a.dxf", "opened", handle("a.dxf")),
      recent.note("b.dxf", "opened", handle("b.dxf")),
      recent.note("c.dxf", "opened", handle("c.dxf")),
    ]);
    expect(names(recent)).toEqual(["c.dxf", "b.dxf", "a.dxf"]);
    expect((await backend.readEntries()).map((e) => e.name)).toEqual(["c.dxf", "b.dxf", "a.dxf"]);
  });

  it("stamps an open with the moment it was requested, not the moment the queue got to it", async () => {
    const clock = vi.spyOn(Date, "now");
    try {
      const backend = memoryRecentBackend();
      let release: () => void = () => undefined;
      const gate = new Promise<void>((resolve) => {
        release = resolve;
      });
      const recent = new RecentFiles({
        ...backend,
        putHandle: async (id, h) => {
          if (h.name === "a.dxf") await gate;
          return backend.putHandle(id, h);
        },
      });
      clock.mockReturnValue(1_000);
      const first = recent.note("a.dxf", "opened", handle("a.dxf"));
      clock.mockReturnValue(2_000);
      const second = recent.note("b.dxf", "opened");
      clock.mockReturnValue(9_000);
      release();
      await Promise.all([first, second]);
      const stamps = Object.fromEntries(recent.store.getState().entries.map((e) => [e.name, e.openedAt]));
      expect(stamps).toEqual({ "a.dxf": 1_000, "b.dxf": 2_000 });
    } finally {
      clock.mockRestore();
    }
  });

  it("forgets one file or all of them, with their handles", async () => {
    const backend = memoryRecentBackend();
    const recent = new RecentFiles(backend);
    await recent.note("a.dxf", "opened", handle("a.dxf"));
    await recent.note("b.dxf", "opened", handle("b.dxf"));
    const [b, a] = recent.store.getState().entries;
    await recent.forget(a?.id ?? "");
    expect(names(recent)).toEqual(["b.dxf"]);
    expect(await backend.handleIds()).toEqual([b?.id]);
    await recent.clear();
    expect(names(recent)).toEqual([]);
    expect(await backend.handleIds()).toEqual([]);
    expect(await backend.readEntries()).toEqual([]);
  });

  it("removes handles whose entry no longer exists when it loads", async () => {
    const backend = memoryRecentBackend();
    await backend.putHandle("orphan", handle("x.dxf"));
    await new RecentFiles(backend).load();
    expect(await backend.handleIds()).toEqual([]);
  });

  describe("reopen", () => {
    async function remembered(h: FakeHandle | undefined) {
      const recent = new RecentFiles(memoryRecentBackend());
      await recent.note("a.dxf", "opened", h);
      return { recent, id: recent.store.getState().entries[0]?.id ?? "" };
    }

    it("gives the file back through its handle", async () => {
      const h = handle("a.dxf");
      const { recent, id } = await remembered(h);
      const result = await recent.reopen(id);
      expect(result).toMatchObject({ kind: "file", handle: h });
      expect(result?.kind === "file" && result.file.name).toBe("a.dxf");
    });

    it("asks the browser for permission again when it was forgotten", async () => {
      const h = handle("a.dxf", { permission: "prompt" });
      const { recent, id } = await remembered(h);
      expect((await recent.reopen(id))?.kind).toBe("file");
      expect(h.permission).toBe("granted");
    });

    it("says so when the person refuses, and keeps the entry", async () => {
      const h = handle("a.dxf", { permission: "prompt", grants: "denied" });
      const { recent, id } = await remembered(h);
      expect(await recent.reopen(id)).toEqual({ kind: "denied", name: "a.dxf" });
      expect(names(recent)).toEqual(["a.dxf"]);
    });

    it("forgets a file that is gone", async () => {
      const h = handle("a.dxf", { failure: "NotFoundError" });
      const { recent, id } = await remembered(h);
      expect(await recent.reopen(id)).toEqual({ kind: "missing", name: "a.dxf" });
      expect(names(recent)).toEqual([]);
    });

    it("asks the person to pick a file that has no handle", async () => {
      const { recent, id } = await remembered(undefined);
      expect(await recent.reopen(id)).toEqual({ kind: "pick", name: "a.dxf" });
      expect(names(recent)).toEqual(["a.dxf"]);
    });

    it("knows nothing of an id that is not in the list", async () => {
      const { recent } = await remembered(undefined);
      expect(await recent.reopen("nope")).toBeNull();
    });
  });

  it("keeps entries recorded while the list was still loading in front of the stored ones", async () => {
    const backend = memoryRecentBackend();
    const stored: RecentEntry = { id: "old", name: "old.dxf", openedAt: 1, savedAt: null, handle: false };
    await backend.writeEntries([stored]);
    const recent = new RecentFiles(backend);
    const loading = recent.load();
    await recent.note("new.dxf", "opened");
    await loading;
    expect(names(recent)).toEqual(["new.dxf", "old.dxf"]);
  });
});
