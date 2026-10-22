// The workbench against the real engine worker (needs `cargo xtask wasm --dev`): typing at the command
// line draws, the history records the prompts, undo works, the toggles follow the engine.
import { createEngine, memoryJournal } from "@bidcad/engine-client";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../test/styles.ts";
import { resetStorage } from "../../test/helpers.ts";
import { BidCadWorkbench } from "../BidCadWorkbench.tsx";

beforeEach(() => resetStorage());

const host = () => screen.getByTestId("canvas-host");
const revision = () => Number(host().dataset.revision);
const entities = () => Number(host().dataset.entities);

async function start() {
  render(
    <div style={{ height: "700px" }}>
      <BidCadWorkbench locale="en" engine={() => createEngine({ journal: memoryJournal() })} />
    </div>,
  );
  await waitFor(() => expect(host().dataset.engine).toBe("ready"), { timeout: 30_000 });
  await waitFor(() => expect(screen.getByRole("tab", { name: /Drawing/ })).toBeTruthy());
  return screen.getByRole("textbox", { name: "Command line" });
}

function historyText(): string {
  return screen.getByRole("log", { name: "Command history" }).textContent ?? "";
}

describe("workbench with the real engine", () => {
  it("draws a closed line typed at the command line and records the prompts", async () => {
    const input = await start();
    const before = revision();
    await userEvent.click(input);
    await userEvent.keyboard("line 0,0 10,0 10,10 c{Enter}");
    await waitFor(() => expect(entities(), historyText()).toBe(3), {
      timeout: 10_000,
    });
    expect(revision()).toBeGreaterThan(before);
    const history = historyText();
    expect(history).toContain("Command: LINE");
    expect(history).toMatch(/Specify first point:\s*0,0/);
    expect(history).toMatch(/\[[^\]]*Close[^\]]*\][^\n]*c/);
  });

  it("draws a circle and undoes it with Ctrl+Z", async () => {
    const input = await start();
    await userEvent.click(input);
    await userEvent.keyboard("circle 0,0 5 ");
    await waitFor(() => expect(entities()).toBe(1), { timeout: 10_000 });
    await userEvent.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(entities(), historyText()).toBe(0), { timeout: 10_000 });
  });

  it("toggles ORTHO with F8 and shows it pressed", async () => {
    const input = await start();
    const ortho = screen.getByRole("button", { name: "ORTHO" });
    await waitFor(() => expect(ortho).toHaveProperty("disabled", false));
    const was = ortho.getAttribute("aria-pressed");
    await userEvent.click(input);
    await userEvent.keyboard("{F8}");
    await waitFor(() => expect(ortho.getAttribute("aria-pressed")).not.toBe(was));
  });
});
