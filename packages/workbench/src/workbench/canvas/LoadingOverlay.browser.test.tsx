import type { Loading } from "@bidcad/protocol";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { paramsOf, renderWithEngine } from "../../../test/render.tsx";
import { show3dView, threeEngine } from "../../../test/three.ts";

const message = () => screen.queryByTestId("loading");
const later = (ms: number) => act(() => new Promise((done) => setTimeout(done, ms)));

async function open() {
  resetStorage();
  const engine = threeEngine();
  await renderWithEngine(engine);
  const say = (loading: Loading | null) => act(() => engine.emitLoading(loading));
  return { engine, say };
}

it("says nothing about what is quickly done", async () => {
  const { say } = await open();
  say({ stage: "reading", done: 0, total: 0 });
  await later(100);
  expect(message()).toBeNull();
  say(null);
  await later(400);
  expect(message()).toBeNull();
});

it("follows a file from reading to the picture without blinking", async () => {
  const { say } = await open();
  say({ stage: "reading", done: 0, total: 0 });
  await waitFor(() => expect(message()?.textContent).toContain("Reading the file"));
  expect(message()?.tagName).toBe("OUTPUT");
  expect(screen.getByTestId("loading-bar").dataset.part).toBe("unknown");
  say({ stage: "building", done: 0, total: 0 });
  expect(message()?.textContent).toContain("Building the drawing");
  // One piece of work ends as the next begins.
  say(null);
  say({ stage: "drawing", done: 0, total: 0 });
  expect(message()?.textContent).toContain("Drawing it on the screen");
  say(null);
  await waitFor(() => expect(message()).toBeNull());
});

it("counts the objects of the 3D view, and steps aside once there is something to see", async () => {
  const { engine, say } = await open();
  say({ stage: "scene", done: 0, total: 240 });
  await waitFor(() => expect(message()?.textContent).toContain("0 of 240"));
  await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
  await waitFor(() =>
    expect(paramsOf(engine, "cmd.execute")).toContainEqual({ id: "view3d", params: { on: false } }),
  );
  const middle = () => {
    const box = (message() as HTMLElement).getBoundingClientRect();
    return box.left + box.width / 2;
  };
  const centred = middle();
  say({ stage: "scene", done: 60, total: 240 });
  expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
  expect(screen.getByTestId("loading-bar").dataset.part).toBe("0.25");
  expect(middle()).toBeLessThan(centred);
  say({ stage: "plants", done: 200, total: 240 });
  expect(message()?.textContent).toContain("Adding the plants");
  say({ stage: "details", done: 1, total: 9 });
  expect(message()?.textContent).toContain("Adding textures");
  // Walking has its hint in that corner. Its parts are here first: on a busy machine they take longer than the wait below.
  await Promise.all([import("../three/View3dOverlay.tsx"), import("../three/WalkOverlay.tsx")]);
  act(() => show3dView(engine, { objects: 3, walking: true }));
  const hint = await screen.findByRole("region", { name: "How to walk" }, { timeout: DIALOG_TIMEOUT });
  const [note, lower] = [(message() as HTMLElement).getBoundingClientRect(), hint.getBoundingClientRect()];
  expect(note.bottom < lower.top || note.left > lower.right).toBe(true);
});

it("ends work that can be ended with Cancel and with Esc, and leaves the selection alone", async () => {
  const { engine, say } = await open();
  // It cannot yet.
  say({ stage: "filming", done: 0, total: 0 });
  await waitFor(() => expect(message()?.textContent).toBe("Looking for the best shots…"));
  expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
  say({ stage: "filming", done: 37, total: 100, stop: 5 });
  expect(screen.getByTestId("loading-bar").dataset.part).toBe("0.37");
  expect(message()?.textContent).toBe("Looking for the best shots…");
  await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(engine.stopped).toEqual([5]);
  say({ stage: "working", done: 40, total: 100, stop: 6 });
  expect(message()?.textContent).toBe("Working…");
  await userEvent.keyboard("{Escape}");
  expect(engine.stopped).toEqual([5, 6]);
  expect(paramsOf(engine, "cmd.cancel")).toEqual([]);
  // Without it Esc is what it always was.
  say(null);
  await userEvent.keyboard("{Escape}");
  await waitFor(() => expect(paramsOf(engine, "cmd.cancel")).toHaveLength(1));
  expect(engine.stopped).toEqual([5, 6]);
});

it("stops with an engine that crashed", async () => {
  const { engine, say } = await open();
  say({ stage: "saving", done: 0, total: 0 });
  await waitFor(() => expect(message()).toBeTruthy());
  act(() => engine.emitCrash({ reason: "panic", message: "boom", respawning: true }));
  await waitFor(() => expect(message()).toBeNull());
});
