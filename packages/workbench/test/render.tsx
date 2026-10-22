import type { FakeEngine } from "@bidcad/engine-client/testing";
import { render, screen, waitFor } from "@testing-library/react";
import { expect } from "vitest";
import { BidCadWorkbench, type BidCadWorkbenchProps } from "../src/BidCadWorkbench.tsx";
import { workbenchEngine } from "./engine.ts";

/** Renders the workbench on a fake engine and waits until it is ready (registry and toggles loaded). */
export async function renderWithEngine(
  engine: FakeEngine = workbenchEngine(),
  props: Omit<BidCadWorkbenchProps, "engine"> = {},
) {
  const view = render(
    <div style={{ height: "700px", display: "flex" }}>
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

/** The params of every call of one method. */
export function paramsOf(engine: FakeEngine, method: Parameters<FakeEngine["callsOf"]>[0]): unknown[] {
  return engine.callsOf(method).map((c) => c.params);
}
