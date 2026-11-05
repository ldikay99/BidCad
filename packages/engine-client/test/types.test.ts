import type {
  EntitiesSummary,
  FontList,
  FontNeeds,
  FontRegistered,
  Opened,
  Saved,
  TablesSummary,
  VfsFile,
  VfsListing,
  VfsRemoved,
} from "@bidcad/protocol";
import { describe, expect, expectTypeOf, it } from "vitest";
import type {
  CallArgs,
  CanvasOptions,
  ExtCallArgs,
  ExtParamsOf,
  ExtReply,
  ParamsOf,
  Reply,
} from "../src/client.ts";
import { memoryJournal } from "../src/journal.ts";

describe("typed calls", () => {
  it("infers params and results from the generated protocol", () => {
    expectTypeOf<ParamsOf<"cmd.line">>().toEqualTypeOf<{ text: string }>();
    expectTypeOf<ParamsOf<"cmd.cancel">>().toEqualTypeOf<undefined>();
    expectTypeOf<Reply<"doc.open">["value"]>().toEqualTypeOf<Opened>();
    expectTypeOf<Reply<"doc.save">["value"]>().toEqualTypeOf<Saved>();
    expectTypeOf<Reply<"query.tables">["value"]>().toEqualTypeOf<TablesSummary>();
    expectTypeOf<Reply<"query.entities">["value"]>().toEqualTypeOf<EntitiesSummary>();
    expectTypeOf<Reply<"cmd.cancel">["value"]>().toEqualTypeOf<undefined>();
    // A method with params requires them; one without takes only options.
    expectTypeOf<CallArgs<"cmd.start">[0]>().toEqualTypeOf<{ name: string }>();
    expectTypeOf<CallArgs<"view.get">[0]>().toEqualTypeOf<undefined>();
  });

  it("types the added methods by ExtResults", () => {
    expectTypeOf<ExtReply<"registry.fonts">["value"]>().toEqualTypeOf<FontList>();
    expectTypeOf<ExtReply<"fonts.register">["value"]>().toEqualTypeOf<FontRegistered>();
    expectTypeOf<ExtReply<"fonts.needs">["value"]>().toEqualTypeOf<FontNeeds>();
    expectTypeOf<ExtReply<"vfs.put">["value"]>().toEqualTypeOf<VfsFile>();
    expectTypeOf<ExtReply<"vfs.get">["value"]>().toEqualTypeOf<VfsFile>();
    expectTypeOf<ExtReply<"vfs.list">["value"]>().toEqualTypeOf<VfsListing>();
    expectTypeOf<ExtReply<"vfs.remove">["value"]>().toEqualTypeOf<VfsRemoved>();
    expectTypeOf<ExtParamsOf<"vfs.put">>().toEqualTypeOf<{ path: string }>();
    expectTypeOf<ExtParamsOf<"fonts.register">>().toEqualTypeOf<{ name: string; aliases: Array<string> }>();
    expectTypeOf<ExtCallArgs<"registry.fonts">[0]>().toEqualTypeOf<undefined>();
    expectTypeOf<CanvasOptions["gpu"]>().toEqualTypeOf<
      "auto" | "webgpu" | "webgl" | "canvas2d" | undefined
    >();
    expectTypeOf<CanvasOptions["msaa"]>().toEqualTypeOf<1 | 4 | undefined>();
  });
});

describe("memory journal", () => {
  it("drops the entries a snapshot covers and keeps order", async () => {
    const j = memoryJournal();
    for (let seq = 1; seq <= 5; seq++) {
      await j.append(seq, { kind: "settings", values: { orthomode: seq % 2 === 0 } });
    }
    await j.writeSnapshot({ at: 3, time: 0, active: 0, docs: [] });
    const c = await j.load();
    expect(c.snapshot?.at).toBe(3);
    expect(c.entries.map((e) => e.seq)).toEqual([4, 5]);
    expect(c.env).toEqual([]);
    await j.clear();
    expect(await j.load()).toEqual({ snapshot: null, env: [], entries: [] });
  });

  it("keeps the environment a snapshot covers", async () => {
    const j = memoryJournal();
    const bytes = new Uint8Array([1, 2, 3]).buffer;
    await j.append(1, { kind: "vfsPut", path: "x/site.dxf", bytes });
    await j.append(2, {
      kind: "committed",
      record: { kind: "execute", id: "line", params: null, pickfirst: [], snapshot: false },
    });
    await j.append(3, {
      kind: "font",
      name: "LiberationSans-Regular.ttf",
      aliases: ["arial"],
      url: "/fonts/a.ttf",
    });
    await j.append(4, { kind: "vfsMkdir", path: "lib" });
    await j.writeSnapshot({ at: 3, time: 0, active: 0, docs: [] });
    const c = await j.load();
    expect(c.env.map((r) => [r.seq, r.entry.kind])).toEqual([
      [1, "vfsPut"],
      [3, "font"],
    ]);
    expect(c.entries.map((r) => r.seq)).toEqual([4]);
    // The next snapshot folds what came after; a removal drops what it removed.
    await j.append(5, { kind: "vfsRemove", path: "X" });
    await j.writeSnapshot({ at: 5, time: 0, active: 0, docs: [] });
    expect((await j.load()).env.map((r) => [r.seq, r.entry.kind])).toEqual([
      [3, "font"],
      [4, "vfsMkdir"],
    ]);
  });
});
