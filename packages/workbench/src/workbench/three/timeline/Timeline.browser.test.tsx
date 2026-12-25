import { EngineError } from "@bidcad/engine-client";
import { fakeCamera3d } from "@bidcad/engine-client/testing";
import type { Loading } from "@bidcad/protocol";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, beforeEach, describe, expect, it } from "vitest";
import { page } from "vitest/browser";
import "../../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../../test/helpers.ts";
import { renderWithEngine } from "../../../../test/render.tsx";
import type { Answer } from "../../../../test/three.ts";
import { fakeKeys, tourEngine } from "../../../../test/tour.ts";
import { TIMELINE_STORAGE_KEY } from "./prefs.ts";

// The parts that come when they are needed: a busy machine takes longer to load them than a test waits.
beforeAll(async () => {
  await Promise.all([import("../View3dOverlay.tsx"), import("./Timeline.tsx")]);
}, 120_000);

beforeEach(async () => {
  resetStorage();
  localStorage.removeItem("bidcad:tour-video");
  await page.viewport(1440, 900);
});

// An open timeline makes the 3D view of the next tests low.
afterEach(resetStorage);

const frame = () => new Promise((r) => requestAnimationFrame(r));

/** The workbench with the timeline open; `at`: where the playhead is. */
async function open(
  start: Parameters<typeof tourEngine>[0] = {},
  {
    at = 2,
    answers = {},
    prefs = {},
  }: { at?: number; answers?: Record<string, Answer>; prefs?: object } = {},
) {
  if (Object.keys(prefs).length > 0)
    localStorage.setItem(TIMELINE_STORAGE_KEY, JSON.stringify({ version: 1, state: prefs }));
  const fake = tourEngine(start, answers);
  await renderWithEngine(fake.engine);
  fake.at(at);
  await userEvent.click(
    await screen.findByRole("button", { name: "Animation timeline" }, { timeout: DIALOG_TIMEOUT }),
  );
  const line = await screen.findByRole("region", { name: "Timeline" }, { timeout: DIALOG_TIMEOUT });
  if ((start.keys?.length ?? 1) > 0) await within(line).findByRole("toolbar", { name: "Player" });
  const button = (name: string | RegExp) => within(line).findByRole("button", { name });
  return { ...fake, line, button };
}

/** Where a moment is in the window. */
function xOfMoment(line: HTMLElement, a: [number, HTMLElement], b: [number, HTMLElement], time: number) {
  const middle = (e: HTMLElement) => {
    const r = e.getBoundingClientRect();
    return r.left + r.width / 2;
  };
  void line;
  const per = (middle(b[1]) - middle(a[1])) / (b[0] - a[0]);
  return middle(a[1]) + (time - a[0]) * per;
}

async function drag(
  from: Element,
  to: { x: number; y?: number },
  o: { shiftKey?: boolean; ctrlKey?: boolean; steps?: number; hold?: () => void | Promise<void> } = {},
) {
  const r = from.getBoundingClientRect();
  const [x0, y0] = [r.left + r.width / 2, r.top + r.height / 2];
  const { shiftKey = false, ctrlKey = false, steps = 4, hold } = o;
  const base = {
    pointerId: 7,
    pointerType: "mouse",
    button: 0,
    bubbles: true,
    shiftKey: false,
    ctrlKey: false,
  };
  fireEvent.pointerDown(from, { ...base, clientX: x0, clientY: y0 });
  for (let i = 1; i <= steps; i++) {
    fireEvent.pointerMove(window, {
      ...base,
      shiftKey,
      ctrlKey,
      clientX: x0 + ((to.x - x0) * i) / steps,
      clientY: y0 + (((to.y ?? y0) - y0) * i) / steps,
    });
    await act(async () => void (await frame()));
  }
  await hold?.();
  await act(async () => {
    window.dispatchEvent(
      new PointerEvent("pointerup", { ...base, shiftKey, ctrlKey, clientX: to.x, clientY: to.y ?? y0 }),
    );
    await frame();
  });
}

describe("the timeline", () => {
  it("steps out of the camera and back, and leaves the flight to the engine", async () => {
    const { button, asked } = await open();
    await userEvent.click(await button(/^You look through the camera/));
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    await waitFor(() => expect(asked().at(-1)).toEqual({ tour: "A1", action: "show", look: "free", still }));
    await userEvent.click(await button(/^You see the camera from outside/));
    await waitFor(() =>
      expect(asked().at(-1)).toEqual({ tour: "A1", action: "show", look: "camera", still }),
    );
  });

  it("opens from the tools of the 3D view, closes, gets small, and is remembered", async () => {
    const { line, button, asked } = await open();
    expect(line.getBoundingClientRect().top).toBeGreaterThanOrEqual(
      screen.getByTestId("canvas-host").getBoundingClientRect().bottom - 1,
    );
    await userEvent.click(await button("Only the player"));
    expect(screen.queryByRole("button", { name: /^Key 1/ })).toBeNull();
    expect(within(line).getByRole("slider", { name: "Moment of the animation" })).toBeDefined();
    expect(line.getBoundingClientRect().height).toBeLessThan(48);
    const stored = () => JSON.parse(localStorage.getItem(TIMELINE_STORAGE_KEY) ?? "{}").state;
    expect(stored()).toMatchObject({ open: true, slim: true });
    await userEvent.click(await button("Show the whole timeline"));
    const edge = within(line).getByRole("separator", { name: "Height of the timeline" });
    act(() => edge.focus());
    await userEvent.keyboard("{ArrowUp}{ArrowUp}");
    expect(stored().height).toBe(222);
    await userEvent.click(await button("Close the timeline"));
    expect(screen.queryByRole("region", { name: "Timeline" })).toBeNull();
    expect(stored()).toMatchObject({ open: false, strip: true, slim: false });
    // It leaves a strip where it was, and the keyboard goes there and back.
    const strip = screen.getByRole("button", { name: "Open Timeline" });
    await waitFor(() => expect(document.activeElement).toBe(strip));
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("aria-label")).toBe("Close the timeline"),
    );
    expect(screen.queryByRole("button", { name: "Open Timeline" })).toBeNull();
    // At the moment it was closed at.
    await waitFor(() => expect(asked().at(-1)).toMatchObject({ action: "show", time: 2 }));
  });

  it("leaves a small screen a view: one row of tools and one line for the commands", async () => {
    await page.viewport(1280, 720);
    const { button, line } = await open();
    const canvas = () => screen.getByTestId("canvas-host").getBoundingClientRect().height;
    const history = () => document.querySelector("[role=log]") as Element;
    expect(history().getClientRects()).toHaveLength(0);
    expect(within(line).getByRole("combobox", { name: "Animation" }).getClientRects()).toHaveLength(1);
    const tools = screen.getByRole("toolbar", { name: "3D view tools" });
    const seen = () =>
      [...tools.querySelectorAll("button")].filter((b) => getComputedStyle(b).visibility === "visible");
    const rows = () => new Set(seen().map((b) => Math.round(b.getBoundingClientRect().top / 20))).size;
    await waitFor(() => expect(rows()).toBe(1));
    // Half of it, beside the plan: the others are behind a button.
    const engine = screen.getByTestId("view3d-overlay");
    engine.style.width = "340px";
    const more = await within(tools).findByRole("button", { name: "More tools" });
    await waitFor(() => expect(rows()).toBe(1));
    expect(tools.getBoundingClientRect().width).toBeLessThanOrEqual(340);
    expect(within(tools).getByRole("button", { name: "Animation timeline" })).toBeTruthy();
    expect(within(tools).queryByRole("button", { name: "Export the 3D model" })).toBeNull();
    await userEvent.click(more);
    await within(tools).findByRole("button", { name: "Export the 3D model" });
    await userEvent.click(within(tools).getByRole("button", { name: "Fewer tools" }));
    await waitFor(() => expect(rows()).toBe(1));
    engine.style.width = "";
    await waitFor(() => expect(within(tools).queryByRole("button", { name: "More tools" })).toBeNull());
    // Closing the timeline gives the history its place back.
    const low = canvas();
    await userEvent.click(await button("Close the timeline"));
    await waitFor(() => expect(history().getClientRects()).toHaveLength(1));
    expect(canvas()).toBeGreaterThan(low);
  });

  it("says what to do when there is nothing, with the buttons that do it", async () => {
    const { line, button, ran } = await open({ keys: [] });
    await within(line).findByText(/where your video begins/);
    await userEvent.click(await button("Make a film of the model"));
    await waitFor(() => expect(ran("model3d.tour.film")).toEqual([{ name: "Film", outside: "Outside" }]));
    await button(/^Key 4/);
    await button("Shot 2");
  });

  it("films the model being built, and shows how far it is as a row of its own", async () => {
    const { button, line, ran } = await open({ keys: [] });
    await userEvent.click(await button("Film it being built"));
    await waitFor(() => expect(ran("model3d.tour.build")).toEqual([{ name: "Model being built" }]));
    await userEvent.click(await button("Building and light"));
    await within(line).findByText("Model built");
    // The values go from 0 to 1, without a unit.
    await userEvent.click(await button(/^Model built.*0:02/));
    const value = await within(line).findByRole("textbox", { name: "Value" });
    expect((value as HTMLInputElement).value).toBe("1");
  });

  it("says nothing of an error to who stopped the search", async () => {
    const { button, line, ran } = await open(
      { keys: [] },
      {
        answers: {
          "model3d.tour.build": () => {
            throw new EngineError(
              { code: "cancelled", message: "Nothing changed.", command: "model3d.tour.build" },
              null,
            );
          },
        },
      },
    );
    await userEvent.click(await button("Film it being built"));
    await waitFor(() => expect(ran("model3d.tour.build")).toHaveLength(1));
    await button("Film it being built");
    expect(within(line).queryByText("Nothing changed.")).toBeNull();
    expect(within(line).queryByRole("alert")).toBeNull();
  });

  it("says that shots are looked for, whoever asked for them", async () => {
    const empty = await open({ keys: [] });
    const say = (loading: Loading | null) => act(() => empty.engine.emitLoading(loading));
    say({ stage: "filming", done: 0, total: 0 });
    expect(await within(empty.line).findByText("Looking for the best shots…")).toBeDefined();
    say(null);
    expect(within(empty.line).queryByText("Looking for the best shots…")).toBeNull();
    cleanup();
    // It would come back open, and the button close it.
    localStorage.removeItem(TIMELINE_STORAGE_KEY);
    const { line, engine } = await open();
    act(() => engine.emitLoading({ stage: "filming", done: 0, total: 0 }));
    expect(await within(line).findByText("Looking for the best shots…")).toBeDefined();
  });

  it("makes the first key from the view", async () => {
    const { line, button, ran } = await open({ keys: [] });
    await userEvent.click(await button("Add the first key"));
    await waitFor(() => expect(ran("model3d.tour.new")).toHaveLength(1));
    await within(line).findByText(/go to another place in the 3D view/i);
    expect(within(line).getByRole("button", { name: "Add the next key" })).toBeDefined();
  });

  it("adds the view as a key where the playhead is, and after the last one", async () => {
    const { line, button, changes, at, times } = await open();
    await userEvent.click(await button("Add a key"));
    await waitFor(() => expect(changes).toEqual([[{ do: "add", time: 2, view: true }]]));
    expect((await button(/^Key 2, at 0:02/)).getAttribute("aria-pressed")).toBe("true");
    at(8);
    await userEvent.click(await button("Add the next key"));
    await waitFor(() => expect(times()).toEqual([0, 2, 4, 8, 11]));
    // Longer than before: all of it is in sight again.
    expect((await button(/^Key 5,/)).getBoundingClientRect().right).toBeLessThan(
      line.getBoundingClientRect().right,
    );
    // On a key it corrects it.
    at(4);
    await userEvent.click(await button("Take this view"));
    await waitFor(() => expect(changes.at(-1)).toEqual([{ do: "set", keys: [3], view: true }]));
  });

  it("moves a key with the 3D view following, as one step of undo", async () => {
    const { line, button, changes, asked, times, undo } = await open();
    const [one, two] = [await button(/^Key 1,/), await button(/^Key 2,/)];
    const x = xOfMoment(line, [0, one], [4, two], 6.03);
    await drag(
      two,
      { x },
      {
        hold: async () => {
          // It jumps to the second, and nothing is changed yet.
          expect(screen.getByTestId("snap-line")).toBeDefined();
          await waitFor(() =>
            expect(asked().at(-1)).toMatchObject({
              preview: { changes: [{ do: "move", keys: [2], by: 2 }] },
            }),
          );
          expect(changes).toHaveLength(0);
        },
      },
    );
    await waitFor(() => expect(times()).toEqual([0, 6, 8]));
    expect(changes).toHaveLength(1);
    await waitFor(() => expect(asked().at(-1)).toMatchObject({ preview: null }));
    await button(/^Key 2, at 0:06/);
    undo();
    await button(/^Key 2, at 0:04/);
    expect(times()).toEqual([0, 4, 8]);
  });

  it("gives a drag up with Escape", async () => {
    const { button, changes, asked } = await open();
    const two = await button(/^Key 2,/);
    const { right } = two.getBoundingClientRect();
    await drag(
      two,
      { x: right + 60 },
      {
        hold: () => void fireEvent.keyDown(window, { key: "Escape" }),
      },
    );
    await waitFor(() => expect(asked().at(-1)).toMatchObject({ preview: null }));
    expect(changes).toHaveLength(0);
    await button(/^Key 2, at 0:04/);
  });

  it("takes the later keys along with the switch, and with Shift the other way round", async () => {
    const { line, button, changes, times } = await open();
    const go = async (time: number, o = {}) => {
      const [one, two] = [await button(/^Key 1,/), await button(/^Key 2,/)];
      const now = times()[1] ?? 0;
      await drag(two, { x: xOfMoment(line, [0, one], [now, two], time) }, o);
    };
    const ripple = await button(/Only the key you move changes/);
    await userEvent.click(ripple);
    await go(5);
    await waitFor(() => expect(times()).toEqual([0, 5, 9]));
    await go(4, { shiftKey: true });
    await waitFor(() => expect(times()).toEqual([0, 4, 9]));
    expect(changes.map((c) => c[0]?.ripple ?? false)).toEqual([true, false]);
  });

  it("chooses several with a window or Ctrl, and moves and edits them together", async () => {
    const { line, button, changes, times, ran } = await open();
    const [two, three] = [await button(/^Key 2,/), await button(/^Key 3,/)];
    const lane = two.closest("[data-lane]") as HTMLElement;
    const r = lane.getBoundingClientRect();
    const start = two.getBoundingClientRect().left - 20;
    fireEvent.pointerDown(lane, {
      pointerId: 7,
      pointerType: "mouse",
      button: 0,
      clientX: start,
      clientY: r.top + 4,
    });
    fireEvent.pointerMove(window, {
      pointerId: 7,
      clientX: three.getBoundingClientRect().right,
      clientY: r.bottom - 2,
    });
    await act(async () => void (await frame()));
    act(() => void window.dispatchEvent(new PointerEvent("pointerup", { pointerId: 7 })));
    await within(line).findByText("2 keys");
    // By the keyboard, an image at a time.
    act(() => two.focus());
    await userEvent.keyboard("{Alt>}{Shift>}{ArrowRight}{/Shift}{/Alt}");
    await waitFor(() => expect(times()).toEqual([0, 5, 9]));
    expect(changes).toHaveLength(1);
    const lens = within(line).getByLabelText("Lens");
    await userEvent.clear(lens);
    await userEvent.type(lens, "35{Enter}");
    await waitFor(() => expect(changes.at(-1)).toEqual([{ do: "set", keys: [2, 3], lens: 35 }]));
    // Ctrl adds the first; Delete takes all away in one step.
    fireEvent.pointerDown(await button(/^Key 1,/), {
      pointerId: 8,
      pointerType: "mouse",
      button: 0,
      ctrlKey: true,
    });
    act(() => void window.dispatchEvent(new PointerEvent("pointerup", { pointerId: 8 })));
    await within(line).findByText("3 keys");
    act(() => two.focus());
    await userEvent.keyboard("{Delete}");
    await waitFor(() => expect(ran("model3d.tour.delete")).toEqual([{ tour: "A1" }]));
  });

  it("keeps the keyboard when a finger rests on the rows (regression)", async () => {
    const { line, button, times } = await open();
    const two = await button(/^Key 2,/);
    fireEvent.pointerDown(two, { pointerId: 8, pointerType: "mouse", button: 0 });
    act(() => void window.dispatchEvent(new PointerEvent("pointerup", { pointerId: 8 })));
    const lane = two.closest("[data-lane]") as HTMLElement;
    const r = lane.getBoundingClientRect();
    for (const place of [lane, within(line).getByRole("slider", { name: "Playhead" })]) {
      const finger = { pointerId: 9, pointerType: "touch", button: 0, clientX: r.left + 40 };
      fireEvent.pointerDown(place, { ...finger, clientY: place.getBoundingClientRect().top + 4 });
      // Longer than the workbench waits before it opens the menu of the drawing.
      await act(async () => void (await new Promise((done) => setTimeout(done, 900))));
      expect(screen.queryByRole("menu")).toBeNull();
      expect(line.contains(document.activeElement)).toBe(true);
      act(() => void window.dispatchEvent(new PointerEvent("pointercancel", { pointerId: 9 })));
    }
    await userEvent.keyboard("{Delete}");
    await waitFor(() => expect(times()).toHaveLength(2));
  });

  it("keeps what is chosen while a change is still being made (regression)", async () => {
    const { line, button, changes, engine } = await open();
    const press = async (name: RegExp) => {
      fireEvent.pointerDown(await button(name), { pointerId: 8, pointerType: "mouse", button: 0 });
      act(() => void window.dispatchEvent(new PointerEvent("pointerup", { pointerId: 8 })));
    };
    await press(/^Key 2,/);
    let answer = () => {};
    const held = new Promise<void>((done) => {
      answer = done;
    });
    const call = engine.call.bind(engine);
    engine.call = (async (...args: Parameters<typeof call>) => {
      const reply = await call(...args);
      if (JSON.stringify(args).includes("model3d.tour.change")) await held;
      return reply;
    }) as typeof call;
    const lens = within(line).getByLabelText("Lens");
    await userEvent.clear(lens);
    await userEvent.type(lens, "35{Enter}");
    await waitFor(() => expect(changes.at(-1)).toEqual([{ do: "set", keys: [2], lens: 35 }]));
    await press(/^Key 3,/);
    await act(async () => {
      answer();
      await frame();
    });
    expect((await button(/^Key 3,/)).getAttribute("aria-pressed")).toBe("true");
    expect((await button(/^Key 2,/)).getAttribute("aria-pressed")).toBe("false");
  });

  it("stops and goes to the start at once, however long the engine takes", async () => {
    const { line, button, asked, engine } = await open();
    act(() => within(line).getByRole("slider", { name: "Playhead" }).focus());
    await userEvent.keyboard(" ");
    await button("Pause (Space)");
    await waitFor(() => expect(asked().at(-1)).toMatchObject({ action: "play" }));
    let answer = () => {};
    const held = new Promise<void>((done) => {
      answer = done;
    });
    const ext = engine.ext.bind(engine);
    engine.ext = (async (...args: Parameters<typeof ext>) => {
      await held;
      return ext(...args);
    }) as typeof ext;
    const before = asked().length;
    const moment = within(line).getByRole("textbox", { name: /^Moment/ }) as HTMLInputElement;
    await userEvent.keyboard(" ");
    await button("Play (Space)");
    // Pictures made before the engine heard of it do not move the playhead.
    const stopped = moment.value;
    act(() => engine.emitCamera3d(fakeCamera3d({ tourTime: 3.5 })));
    expect(moment.value).toBe(stopped);
    await userEvent.keyboard("{Home}");
    expect(moment.value).toBe("0:00:00");
    expect(asked()).toHaveLength(before);
    await act(async () => {
      answer();
      await frame();
    });
    await waitFor(() =>
      expect(
        asked()
          .slice(before)
          .map((q) => q.action),
      ).toEqual(["pause", "seek"]),
    );
    await button("Play (Space)");
    expect(moment.value).toBe("0:00:00");
  });

  it("takes keys away at once, and only those however often Delete is pressed", async () => {
    const { button, changes, times, engine } = await open({ keys: fakeKeys([0, 2, 4, 6, 8]) });
    let answer = () => {};
    const held = new Promise<void>((done) => {
      answer = done;
    });
    const call = engine.call.bind(engine);
    engine.call = (async (...args: Parameters<typeof call>) => {
      if (JSON.stringify(args).includes("model3d.tour.change")) await held;
      return call(...args);
    }) as typeof call;
    const press = async (name: RegExp) => {
      fireEvent.pointerDown(await button(name), { pointerId: 8, pointerType: "mouse", button: 0 });
      act(() => void window.dispatchEvent(new PointerEvent("pointerup", { pointerId: 8 })));
    };
    const seen = async (name: RegExp) => getComputedStyle(await button(name)).opacity;
    await press(/^Key 2,/);
    await userEvent.keyboard("{Delete}{Delete}");
    expect(await seen(/^Key 2,/)).toBe("0");
    // The number of another key would soon be that of its neighbour.
    await press(/^Key 3,/);
    await userEvent.keyboard("{Delete}");
    expect(await seen(/^Key 3,/)).toBe("1");
    expect(changes).toHaveLength(0);
    await act(async () => {
      answer();
      await frame();
    });
    await waitFor(() => expect(times()).toEqual([0, 4, 6, 8]));
    await waitFor(async () => expect(await seen(/^Key 2,/)).toBe("1"));
    expect(changes).toHaveLength(1);
  });

  it("brings keys back that the engine does not take away", async () => {
    const { line, button } = await open(
      {},
      { answers: { "model3d.tour.change": new Error("It is locked.") } },
    );
    fireEvent.pointerDown(await button(/^Key 2,/), { pointerId: 8, pointerType: "mouse", button: 0 });
    act(() => void window.dispatchEvent(new PointerEvent("pointerup", { pointerId: 8 })));
    await userEvent.keyboard("{Delete}");
    await within(line).findByText("It is locked.");
    const two = await button(/^Key 2,/);
    await waitFor(() => expect(getComputedStyle(two).opacity).toBe("1"));
    expect(two.getAttribute("aria-pressed")).toBe("true");
  });

  it("copies, pastes and duplicates", async () => {
    const { button, changes, at } = await open();
    const two = await button(/^Key 2,/);
    fireEvent.pointerDown(two, { pointerId: 8, pointerType: "mouse", button: 0 });
    act(() => void window.dispatchEvent(new PointerEvent("pointerup", { pointerId: 8 })));
    await userEvent.keyboard("{Control>}c{/Control}");
    at(6);
    await userEvent.keyboard("{Control>}v{/Control}");
    await waitFor(() =>
      expect(changes.at(-1)).toMatchObject([{ do: "add", time: 6, lens: 24, target: [1, 1, 1.6] }]),
    );
    await userEvent.keyboard("{Control>}d{/Control}");
    await waitFor(() => expect(changes.at(-1)).toEqual([{ do: "copy", keys: [3], to: 7 }]));
  });

  it("shapes the way to the next key with ready-made curves and by hand", async () => {
    const { line, button, changes, asked } = await open();
    await userEvent.click(await button("Curves"));
    await within(line).findByRole("list", { name: "Curves" });
    const point = await within(line).findByRole("slider", { name: "Start of the curve" });
    const r = point.getBoundingClientRect();
    await drag(
      point,
      { x: r.left + 40, y: r.top - 10 },
      {
        hold: () =>
          waitFor(() =>
            expect(asked().at(-1)).toMatchObject({ preview: { changes: [{ do: "set", keys: [1] }] } }),
          ),
      },
    );
    await waitFor(() => expect(changes).toHaveLength(1));
    const [set] = changes[0] ?? [];
    expect(set).toMatchObject({ do: "set", keys: [1] });
    expect(Array.isArray(set?.ease) ? set.ease[0] : 0).toBeGreaterThan(0.33);
    // The ready-made ones.
    fireEvent.pointerDown(await button(/^Key 2,/), { pointerId: 8, pointerType: "mouse", button: 0 });
    act(() => void window.dispatchEvent(new PointerEvent("pointerup", { pointerId: 8 })));
    await userEvent.click(await button(/^Way to the next key/));
    await userEvent.click(await screen.findByRole("button", { name: "Hold" }));
    await waitFor(() => expect(changes.at(-1)).toEqual([{ do: "set", keys: [2], ease: "hold" }]));
  });

  it("plays with Space, goes by images and by keys, and repeats a part", async () => {
    const { line, button, asked, at } = await open();
    const ruler = within(line).getByRole("slider", { name: "Playhead" });
    act(() => ruler.focus());
    await userEvent.keyboard(" ");
    await waitFor(() =>
      expect(asked().at(-1)).toMatchObject({ action: "play", tour: "A1", time: 2, repeat: false }),
    );
    await button("Pause (Space)");
    await userEvent.keyboard(" ");
    await waitFor(() => expect(asked().at(-1)).toMatchObject({ action: "pause" }));
    at(2);
    await userEvent.keyboard("{ArrowRight}");
    await waitFor(() => expect(asked().at(-1)?.time).toBeCloseTo(2 + 1 / 30));
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(asked().at(-1)).toMatchObject({ action: "seek", time: 4 }));
    expect((await button(/^Key 2,/)).getAttribute("aria-pressed")).toBe("true");
    // Typed.
    const moment = within(line).getByRole("textbox", { name: /^Moment/ });
    await userEvent.click(moment);
    await userEvent.keyboard("6.5{Enter}");
    await waitFor(() => expect(asked().at(-1)).toMatchObject({ action: "seek", time: 6.5 }));
    expect(moment).toHaveProperty("value", "0:06:15");
    await userEvent.keyboard("o");
    await screen.findByTestId("part");
    await userEvent.keyboard(" ");
    await waitFor(() =>
      expect(asked().at(-1)).toMatchObject({ action: "play", repeat: true, from: 0, to: 6.5, time: 0 }),
    );
  });

  it("chooses the same keys as the 3D view", async () => {
    const { button, asked, press } = await open();
    press(3);
    await waitFor(async () => expect((await button(/^Key 3,/)).getAttribute("aria-pressed")).toBe("true"));
    fireEvent.pointerDown(await button(/^Key 2,/), { pointerId: 8, pointerType: "mouse", button: 0 });
    act(() => void window.dispatchEvent(new PointerEvent("pointerup", { pointerId: 8 })));
    await waitFor(() => expect(asked()).toContainEqual(expect.objectContaining({ keys: [2] })));
  });

  it("puts shots in another order by dragging", async () => {
    const { button, changes, times } = await open({ keys: fakeKeys([0, 4, 4, 10], { 3: { cut: true } }) });
    const second = await button("Shot 2");
    await drag(second, { x: (await button("Shot 1")).getBoundingClientRect().left + 4 });
    await waitFor(() => expect(changes).toHaveLength(1));
    expect(changes[0]).toEqual([
      { do: "move", keys: [1, 2], by: 17 },
      { do: "move", keys: [3, 4], by: 7 },
      { do: "move", keys: [1, 2, 3, 4], by: -11 },
    ]);
    expect(times()).toEqual([0, 6, 6, 10]);
  });

  it("moves the sun over time on a row of its own", async () => {
    const { line, button, changes } = await open();
    await userEvent.click(await button("Sun and light"));
    await userEvent.click(await button("Add a key of Sun height here"));
    await waitFor(() => expect(changes).toHaveLength(1));
    expect(changes[0]).toMatchObject([{ do: "track", channel: "sunAltitude", keys: [{ time: 2 }] }]);
    const value = await within(line).findByLabelText("Value");
    await userEvent.clear(value);
    await userEvent.type(value, "60{Enter}");
    await waitFor(() =>
      expect(changes.at(-1)).toEqual([
        { do: "track", channel: "sunAltitude", keys: [{ time: 2, value: 60 }] },
      ]),
    );
  });

  it("offers the ready-made shots and says why one cannot be made", async () => {
    const { button, ran } = await open(
      {},
      {
        answers: { "model3d.tour.shot": new Error("There is nothing in front of the camera.") },
      },
    );
    await userEvent.click(await button("Add a shot"));
    await userEvent.click(await screen.findByRole("button", { name: "Rise" }));
    await screen.findAllByText("There is nothing in front of the camera.");
    expect(ran("model3d.tour.shot")).toEqual([
      { kind: "rise", seconds: 5, outside: "Outside", tour: "A1", of: "view" },
    ]);
  });

  it("draws only what moves when one of two hundred keys is dragged", async () => {
    const { button, changes, times } = await open({
      keys: fakeKeys(Array.from({ length: 200 }, (_, i) => i)),
    });
    const ten = await button(/^Key 10,/);
    const lane = ten.closest("[data-lane]") as HTMLElement;
    const touched = new Set<Node>();
    const watch = new MutationObserver((all) => {
      for (const m of all) touched.add(m.target);
    });
    watch.observe(lane, { attributes: true, childList: true, subtree: true });
    const { left } = ten.getBoundingClientRect();
    await drag(ten, { x: left + 30 }, { steps: 10, hold: () => watch.disconnect() });
    await waitFor(() => expect(changes).toHaveLength(1));
    expect(times()).toHaveLength(200);
    // The key and its diamond, the one it was chosen instead of, and the line of the way.
    expect(touched.size).toBeLessThan(12);
  });
});
