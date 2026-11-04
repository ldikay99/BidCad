import { describe, expect, it } from "vitest";
import { lastUsed, RECENT_LIMIT, type RecentEntry, record, remove, sanitizeEntries } from "./model.ts";

const entry = (id: string, name: string, extra: Partial<RecentEntry> = {}): RecentEntry => ({
  id,
  name,
  openedAt: 1,
  savedAt: null,
  handle: false,
  ...extra,
});

describe("record", () => {
  it("puts a new file first", () => {
    const { entries, dropped } = record(
      [entry("a", "a.dxf")],
      { name: "b.dxf", handle: true, how: "opened", at: 50 },
      "b",
    );
    expect(entries).toEqual([
      { id: "b", name: "b.dxf", openedAt: 50, savedAt: null, handle: true },
      entry("a", "a.dxf"),
    ]);
    expect(dropped).toEqual([]);
  });

  it("moves a file that is opened again to the front instead of listing it twice, ignoring case", () => {
    const before = [entry("a", "a.dxf"), entry("b", "B.dxf", { savedAt: 9 })];
    const { entries } = record(before, { name: "b.DXF", handle: false, how: "opened", at: 70 });
    expect(entries.map((e) => e.id)).toEqual(["b", "a"]);
    expect(entries[0]).toMatchObject({ name: "b.DXF", openedAt: 70, savedAt: 9 });
  });

  it("notes a save without losing when it was opened", () => {
    const { entries } = record([entry("a", "a.dxf", { openedAt: 5 })], {
      name: "a.dxf",
      handle: false,
      how: "saved",
      at: 80,
    });
    expect(entries[0]).toMatchObject({ openedAt: 5, savedAt: 80 });
    expect(lastUsed(entries[0] as RecentEntry)).toBe(80);
  });

  it("keeps a stored handle when the same name comes back without one (the file input)", () => {
    const { entries } = record([entry("a", "a.dxf", { handle: true })], {
      name: "a.dxf",
      handle: false,
      how: "opened",
      at: 90,
    });
    expect(entries).toHaveLength(1);
    expect(entries[0]?.handle).toBe(true);
  });

  it("lists two files of the same name apart when they have different handles, and merges them when told they are the same", () => {
    const before = [entry("a", "plan.dxf", { handle: true })];
    const apart = record(before, { name: "plan.dxf", handle: true, how: "opened", at: 10 }, "new");
    expect(apart.entries.map((e) => e.id)).toEqual(["new", "a"]);
    const same = record(before, { name: "plan.dxf", handle: true, how: "opened", at: 10, sameAs: "a" });
    expect(same.entries.map((e) => e.id)).toEqual(["a"]);
  });

  it("cuts the list and says which entries dropped out", () => {
    const many = Array.from({ length: RECENT_LIMIT }, (_, i) => entry(`id${i}`, `f${i}.dxf`));
    const { entries, dropped } = record(many, { name: "new.dxf", handle: true, how: "opened", at: 5 }, "n");
    expect(entries).toHaveLength(RECENT_LIMIT);
    expect(entries[0]?.id).toBe("n");
    expect(dropped).toEqual([`id${RECENT_LIMIT - 1}`]);
  });
});

describe("record order and time", () => {
  it("puts the file opened last in front when several are opened in the same millisecond", () => {
    let list: RecentEntry[] = [];
    for (const [id, name] of [
      ["a", "a.dxf"],
      ["b", "b.dxf"],
      ["c", "c.dxf"],
    ] as const) {
      list = record(list, { name, handle: false, how: "opened", at: 100 }, id).entries;
    }
    expect(list.map((e) => e.name)).toEqual(["c.dxf", "b.dxf", "a.dxf"]);
    // Opening a file that is already listed in that same millisecond still moves it to the front.
    list = record(list, { name: "a.dxf", handle: false, how: "opened", at: 100 }).entries;
    expect(list.map((e) => e.name)).toEqual(["a.dxf", "c.dxf", "b.dxf"]);
  });

  it("never stamps a file older than the files behind it when the clock went backwards", () => {
    const list = [
      entry("a", "a.dxf", { openedAt: 500 }),
      entry("b", "b.dxf", { openedAt: 400, savedAt: 450 }),
    ];
    const { entries } = record(list, { name: "c.dxf", handle: false, how: "opened", at: 300 }, "c");
    expect(entries.map((e) => e.name)).toEqual(["c.dxf", "a.dxf", "b.dxf"]);
    expect(entries.map(lastUsed)).toEqual([500, 500, 450]);
  });

  it("keeps the real time when it is later than every other entry", () => {
    const { entries } = record([entry("a", "a.dxf", { openedAt: 5 })], {
      name: "b.dxf",
      handle: false,
      how: "saved",
      at: 9,
    });
    expect(entries[0]).toMatchObject({ name: "b.dxf", savedAt: 9, openedAt: 9 });
  });
});

describe("sanitizeEntries", () => {
  it("keeps valid entries and drops everything else", () => {
    const entries = sanitizeEntries({
      version: 1,
      entries: [
        { id: "a", name: "a.dxf", openedAt: 1, savedAt: 2, handle: true },
        { id: "a", name: "dup.dxf", openedAt: 1 },
        { id: "", name: "x.dxf", openedAt: 1 },
        { id: "b", name: "", openedAt: 1 },
        { id: "c", name: "c.dxf", openedAt: "yesterday" },
        { id: "d", name: "d.dxf", openedAt: 3, savedAt: "no", handle: "yes" },
        "text",
        null,
      ],
    });
    expect(entries).toEqual([
      { id: "a", name: "a.dxf", openedAt: 1, savedAt: 2, handle: true },
      { id: "d", name: "d.dxf", openedAt: 3, savedAt: null, handle: false },
    ]);
  });

  it("accepts nothing from data of another shape", () => {
    for (const bad of [null, 5, "x", [], {}, { entries: "no" }]) expect(sanitizeEntries(bad)).toEqual([]);
  });

  it("never returns more than the limit", () => {
    const entries = Array.from({ length: 50 }, (_, i) => ({ id: `i${i}`, name: `n${i}`, openedAt: i }));
    expect(sanitizeEntries({ entries })).toHaveLength(RECENT_LIMIT);
  });
});

describe("remove", () => {
  it("drops one entry", () => {
    expect(remove([entry("a", "a"), entry("b", "b")], "a").map((e) => e.id)).toEqual(["b"]);
  });
});
