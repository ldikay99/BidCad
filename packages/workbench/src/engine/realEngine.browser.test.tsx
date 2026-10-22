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

  it("writes each answered prompt to the history exactly once", async () => {
    const input = await start();
    await userEvent.click(input);
    await userEvent.keyboard("line 0,0 10,0 {Enter}");
    await waitFor(() => expect(entities(), historyText()).toBe(1), { timeout: 10_000 });
    await waitFor(() =>
      expect(screen.getByRole("log", { name: "Command prompt" }).textContent).toContain("Command:"),
    );
    const lines = [...screen.getByRole("log", { name: "Command history" }).querySelectorAll("p")].map(
      (p) => p.textContent ?? "",
    );
    const count = (text: string) => lines.filter((l) => l.includes(text)).length;
    expect(count("Specify first point: 0,0"), lines.join("\n")).toBe(1);
    expect(count("Specify next point or [Undo]: 10,0"), lines.join("\n")).toBe(1);
  });

  it("sends what is typed into dynamic input as one entry", async () => {
    const input = await start();
    await userEvent.click(input);
    await userEvent.keyboard("line 0,0 ");
    await waitFor(() => expect(historyText()).toContain("Specify first point: 0,0"), { timeout: 10_000 });
    // The pointer over the canvas: dynamic input shows its fields beside it.
    const canvas = host().querySelector("canvas");
    if (canvas === null) throw new Error("no canvas");
    const box = canvas.getBoundingClientRect();
    canvas.dispatchEvent(
      new PointerEvent("pointermove", {
        clientX: box.left + box.width / 2 + 40,
        clientY: box.top + box.height / 2 - 30,
        bubbles: true,
      }),
    );
    const distance = await screen.findByRole("textbox", { name: "Distance" }, { timeout: 10_000 });
    expect(screen.getByRole("textbox", { name: "Angle" })).toBeTruthy();
    // Typing into the (empty) command line goes to the fields; Tab moves to the angle.
    await userEvent.click(input);
    await userEvent.keyboard("10");
    await waitFor(() => expect(distance).toHaveProperty("value", "10"));
    await userEvent.keyboard("{Tab}45{Enter}");
    await waitFor(() => expect(historyText()).toContain("@10<45"), { timeout: 10_000 });
    await waitFor(() => expect(entities()).toBe(1));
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
