// Clicks and keys wait for the commands sent before them: a person (or a script) faster than the engine never
// acts on the state from before.
import type { PointerEvent } from "@bidcad/engine-client";
import { createFakeEngine, FAKE_DRAFTING } from "@bidcad/engine-client/testing";
import { describe, expect, it } from "vitest";
import { EngineSession } from "./session.ts";

const press: PointerEvent = {
  kind: "down",
  x: 10,
  y: 20,
  button: 0,
  buttons: 1,
  modifiers: { shift: false, ctrl: false, alt: false, meta: false },
  time: 1,
};

/** Long enough for everything that needs no answer. */
const settle = () => new Promise((done) => setTimeout(done, 5));

async function started() {
  const engine = createFakeEngine();
  const session = new EngineSession({} as never, true);
  session.start(() => engine);
  await engine.ready;
  await settle();
  const seen: string[] = [];
  /** What is called is noted, and answered when `answer` says so. */
  const waiting: Array<() => void> = [];
  const slow = (method: "cmd.line" | "cmd.start" | "input.pointer" | "cmd.execute", then?: () => void) =>
    engine.handle(method, (params: unknown) => {
      seen.push(`${method} ${JSON.stringify(params)}`);
      return new Promise((done) => {
        waiting.push(() => {
          then?.();
          done({} as never);
        });
      }) as never;
    });
  const answer = async () => {
    waiting.shift()?.();
    await settle();
  };
  return { session, engine, seen, slow, answer };
}

describe("what is done in the drawing", () => {
  it("goes at once while nothing waits", async () => {
    const { session, seen, slow } = await started();
    slow("input.pointer");
    void session.input("input.pointer", press);
    await settle();
    expect(seen).toHaveLength(1);
    // A second press does not wait for the answer to the first.
    void session.input("input.pointer", { ...press, kind: "up" });
    await settle();
    expect(seen).toHaveLength(2);
    session.stop();
  });

  it("waits for all that was typed before it", async () => {
    const { session, seen, slow, answer } = await started();
    slow("cmd.line");
    slow("input.pointer");
    void session.submit("line");
    void session.submit("0,0");
    void session.input("input.pointer", press);
    void session.submit("5,5");
    await settle();
    expect(seen).toHaveLength(1);
    await answer();
    expect(seen.map((s) => s.split(" ")[0])).toEqual(["cmd.line", "cmd.line"]);
    await answer();
    expect(seen.at(-1)).toContain("input.pointer");
    // And what is typed after the press waits for what the press did.
    await answer();
    expect(seen.at(-1)).toContain("5,5");
    session.stop();
  });

  it("does not hold a command back for a move of the pointer", async () => {
    const { session, seen, slow } = await started();
    slow("cmd.line");
    slow("input.pointer");
    void session.input("input.pointer", { ...press, kind: "move", button: -1, buttons: 0 });
    void session.submit("line");
    await settle();
    expect(seen).toHaveLength(2);
    session.stop();
  });

  it("a word typed behind a command that is starting answers that command", async () => {
    const { session, slow, seen, answer } = await started();
    slow("cmd.start", () => session.store.setState({ running: "TEXT" }));
    slow("cmd.line");
    session.setTypedCommandHandler(() => {
      throw new Error("no dialog is wanted here");
    });
    void session.startCommand("text");
    void session.submit("export");
    await settle();
    await answer();
    expect(seen.at(-1)).toContain("export");
    session.stop();
  });

  it("does not wait for what the palettes read, and they see what was done before", async () => {
    const { session, seen, slow, answer } = await started();
    slow("cmd.line");
    slow("cmd.execute");
    slow("input.pointer");
    void session.submit("line");
    void session.read("getvar", { name: "CLAYER" });
    void session.read("getvar", { name: "LUPREC" });
    await settle();
    expect(seen).toHaveLength(1);
    await answer();
    // Both together, and neither holds up the split view, a click or a typed word.
    expect(seen).toHaveLength(3);
    void session.input("input.pointer", press);
    void session.executeCommand("view3d.split", { on: true });
    await settle();
    expect(seen.at(-1)).toContain("input.pointer");
    session.stop();
  });

  it("two quick presses of a switch turn it on and off again", async () => {
    const { session, engine } = await started();
    session.store.setState({ drafting: { ...FAKE_DRAFTING, orthomode: false } });
    const flip = () => session.changeSettings((now) => ({ orthomode: !now.orthomode }));
    await Promise.all([flip(), flip()]);
    const told = engine.calls.filter((c) => c.method === "settings.set").map((c) => c.params);
    expect(told).toEqual([{ values: { orthomode: true } }, { values: { orthomode: false } }]);
    session.stop();
  });
});
