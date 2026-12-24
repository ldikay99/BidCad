import type { FakeEngine } from "@bidcad/engine-client/testing";
import { render, screen, waitFor } from "@testing-library/react";
import { expect } from "vitest";
import { BidCadWorkbench, type BidCadWorkbenchProps } from "../src/BidCadWorkbench.tsx";
import { workbenchEngine } from "./engine.ts";

/** Renders the workbench on a fake engine and waits until it is ready (registry and toggles loaded). */
export async function renderWithEngine(
  engine: FakeEngine = workbenchEngine(),
  props: Omit<BidCadWorkbenchProps, "engine"> = {},
  high = 700,
) {
  const view = render(
    <div style={{ height: `${high}px`, display: "flex" }}>
      <BidCadWorkbench locale="en" theme="dark" {...props} engine={() => engine} />
    </div>,
  );
  await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready"));
  await waitFor(() => expect(engine.callsOf("registry.commands").length).toBeGreaterThan(0));
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "ORTHO" })).toHaveProperty("disabled", false),
  );
  return { view, engine, input: screen.getByRole("textbox", { name: "Command line" }) };
}

/** Commands the palettes run on their own to read state (they change nothing). */
const READ_COMMANDS = new Set(["properties", "getvar"]);

/**
 * The params of every call of one method that a person (or the test) caused. The workbench also makes
 * calls of its own that change nothing the test is about: the properties palette reads values with
 * `properties` and `getvar`, the watcher for missing fonts reads `fonts`, and the canvas colours are sent as a `settings.set` that carries only a
 * theme. Those are left out.
 */
export function paramsOf(engine: FakeEngine, method: Parameters<FakeEngine["callsOf"]>[0]): unknown[] {
  return engine
    .callsOf(method)
    .map((c) => c.params)
    .filter((params) => {
      const p = params as { id?: unknown; params?: unknown; theme?: unknown; values?: unknown } | undefined;
      if (method === "cmd.execute" && p?.id === "fonts") return JSON.stringify(p.params) !== "{}";
      if (method === "cmd.execute") return !(typeof p?.id === "string" && READ_COMMANDS.has(p.id));
      if (method === "settings.set") {
        const only =
          p?.theme !== undefined && Object.keys((p.values as object | undefined) ?? {}).length === 0;
        return !only;
      }
      return true;
    });
}

/** The params of every `new` command a person (or the test) ran after the engine's startup setup. */
export function newCalls(engine: FakeEngine): unknown[] {
  return (paramsOf(engine, "cmd.execute") as Array<{ id?: string; params?: { startup?: boolean } }>)
    .filter((p) => p.id === "new" && p.params?.startup !== true)
    .map((p) => p.params);
}
