import type { EntitiesSummary, Opened, Saved, TablesSummary } from "@bidcad/protocol";
import { describe, expect, expectTypeOf, it } from "vitest";
import type { CallArgs, ParamsOf, Reply } from "../src/client.ts";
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
    await j.clear();
    expect(await j.load()).toEqual({ snapshot: null, entries: [] });
  });
});
