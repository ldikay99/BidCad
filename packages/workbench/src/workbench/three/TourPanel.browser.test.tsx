import type {
  JsonValue,
  Tour3dParams,
  VideoCost,
  VideoJob,
  VideoOptions,
  VideoProgress,
  VideoResult,
} from "@bidcad/engine-client";
import { fakeCamera3d } from "@bidcad/engine-client/testing";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { type Answer, openFromToolbar, show3dView, threeEngine } from "../../../test/three.ts";

/** Stands in for the maker of videos: the test ends each one itself. */
const videos = vi.hoisted(
  () =>
    [] as {
      options: VideoOptions;
      cancelled: boolean;
      stopped: boolean;
      progress: (p: Partial<VideoProgress>) => void;
      finish: (r?: Partial<VideoResult>) => void;
      fail: (message: string) => void;
    }[],
);
/** What was measured, and what the test answers. */
const cost = vi.hoisted(() => ({
  asked: [] as VideoOptions[],
  answer: null as VideoCost | null,
  error: null as Error | null,
}));

vi.mock("@bidcad/engine-client", async (original) => ({
  ...(await original<typeof import("@bidcad/engine-client")>()),
  // This browser makes MP4, and WebM only with 30 images a second.
  chooseEncoding: async (v: { fps: number }, container: "mp4" | "webm" = "mp4") =>
    container === "webm" && v.fps !== 30
      ? null
      : {
          container,
          hardware: true,
          config: {
            codec: container === "mp4" ? "avc1.640028" : "vp09.00.40.08",
            bitrate: 8_000_000,
            width: 1920,
            height: 1080,
          },
        },
  measureVideo: async (_engine: unknown, options: VideoOptions) => {
    cost.asked.push(options);
    if (cost.answer === null) throw cost.error ?? new Error("not now");
    return cost.answer;
  },
  renderVideo: (_engine: unknown, options: VideoOptions): VideoJob => {
    let listener: ((p: VideoProgress) => void) | undefined;
    let now: VideoProgress = {
      state: "preparing",
      done: 0,
      frames: 300,
      bytes: 0,
      elapsedMs: 0,
      remainingMs: null,
    };
    let resolve: (r: VideoResult) => void = () => undefined;
    let reject: (e: Error) => void = () => undefined;
    const result = new Promise<VideoResult>((yes, no) => {
      resolve = yes;
      reject = no;
    });
    const report = (p: Partial<VideoProgress>) => {
      now = { ...now, ...p };
      listener?.(now);
    };
    const entry = {
      options,
      cancelled: false,
      stopped: false,
      progress: report,
      finish: (r: Partial<VideoResult> = {}) => {
        report({ state: "done", done: 300 });
        resolve({
          blob: new Blob(["video"], { type: "video/mp4" }),
          container: "mp4",
          codec: "avc1.640028",
          width: options.width,
          height: options.height,
          fps: options.fps ?? 30,
          frames: 300,
          seconds: 10,
          bytes: 5,
          elapsedMs: 10,
          device: "Card",
          spent: { ready: 0, draw: 0, take: 0, wait: 0, all: 0 },
          ...r,
        });
      },
      fail: (message: string) => {
        report({ state: "failed" });
        reject(new Error(message));
      },
    };
    videos.push(entry);
    return {
      result,
      get progress() {
        return now;
      },
      encoding: null,
      onProgress: (l) => {
        listener = l;
        return () => undefined;
      },
      onPreview: () => () => undefined,
      pause: () => report({ state: "paused" }),
      resume: () => report({ state: "rendering" }),
      finish: () => {
        entry.stopped = true;
        entry.finish({ frames: now.done });
      },
      cancel: () => {
        entry.cancelled = true;
        report({ state: "cancelled" });
        reject(new Error("cancelled"));
      },
    };
  },
}));

const stop = (n: number, over: Record<string, JsonValue> = {}): JsonValue => ({
  stop: n,
  from: [n, 0, 1.6],
  to: [n, 1, 1.6],
  lens: 24,
  seconds: 5,
  pause: 0,
  flow: 1,
  ...over,
});
const VISIT: JsonValue = {
  handle: "A1",
  name: "Visit",
  closed: false,
  seconds: 10,
  arrivals: [0, 5, 10],
  stops: [stop(1), stop(2, { pause: 1 }), stop(3)],
};
const FINDING: JsonValue = {
  kind: "crosses",
  stretch: [1, 2],
  seconds: 2.5,
  message: "Between stops 1 and 2 the camera goes through wall W1.",
  fix: { command: "model3d.tour.route", params: { tour: "A1", stop: 1 } },
};

// The first opening loads the code of the view and of the palette: on a busy machine that is no part of a test.
beforeAll(async () => {
  await Promise.all([import("./View3dOverlay.tsx"), import("./PanelHost.tsx"), import("./TourPanel.tsx")]);
}, 120_000);

beforeEach(async () => {
  videos.length = 0;
  cost.asked.length = 0;
  cost.answer = null;
  cost.error = null;
  resetStorage();
  localStorage.removeItem("bidcad:tour-video");
  await page.viewport(1440, 900);
});

async function open(answers: Record<string, Answer> = {}) {
  const engine = threeEngine({
    "model3d.tour.list": { tours: [VISIT], count: 1 },
    "model3d.tour.check": { ok: true, findings: [] },
    ...answers,
  });
  await renderWithEngine(engine);
  show3dView(engine);
  const dialog = await openFromToolbar("Camera tours and videos");
  const ran = (id: string) =>
    engine.calls
      .filter((c) => c.method === "cmd.execute")
      .map((c) => c.params as { id: string; params: Record<string, unknown> })
      .filter((c) => c.id === id)
      .map((c) => c.params);
  const asked = () =>
    engine.calls.filter((c) => c.method === "view3d.tour").map((c) => c.params as Tour3dParams);
  return { engine, dialog, ran, asked };
}

const button = (name: string | RegExp) => screen.findByRole("button", { name }, { timeout: DIALOG_TIMEOUT });

describe("the tours palette", () => {
  it("offers ready-made tours when there are none, and shows the one it made", async () => {
    let made = false;
    const { engine, ran, asked } = await open({
      "model3d.tour.list": () => ({ tours: made ? [VISIT] : [], count: made ? 1 : 0 }),
      "model3d.tour.rooms": () => {
        made = true;
        return { handle: "A1", name: "Visit", ok: true, findings: [] };
      },
    });
    await screen.findByText(/There are no tours yet/);
    await userEvent.click(await button("Through the rooms"));
    await waitFor(() => expect(ran("model3d.tour.rooms")).toHaveLength(1));
    // As the engine tells every change, whoever made it.
    act(() =>
      engine.pushDelta({
        committed: [
          { kind: "execute", id: "model3d.tour.rooms", params: {}, pickfirst: [], snapshot: false },
        ],
      }),
    );
    await screen.findByRole("list", { name: "Stops" });
    await waitFor(() => expect(asked()).toContainEqual({ action: "show", tour: "A1" }));
  });

  it("says why a tour cannot be made", async () => {
    const { dialog } = await open({
      "model3d.tour.rooms": new Error("There are no rooms: a room is a floor with walls around it."),
    });
    await userEvent.click(await button("Through the rooms"));
    expect((await within(dialog).findByRole("alert")).textContent).toContain("There are no rooms");
  });

  it("plays, pauses and scrubs", async () => {
    const { engine, asked } = await open();
    const play = await button("Play");
    await userEvent.click(play);
    expect(asked()).toContainEqual({ action: "play", tour: "A1", speed: 1, repeat: false });
    act(() => {
      show3dView(engine, { tour: { handle: "A1", playing: true, duration: 10, look: "camera", keys: [] } });
      engine.emitCamera3d(fakeCamera3d({ tourTime: 5.2 }));
    });
    await userEvent.click(await button("Pause"));
    expect(asked().at(-1)).toEqual({ action: "pause", tour: "A1" });
    const slider = screen.getByRole("slider", { name: "Moment of the tour" });
    await waitFor(() => expect(slider.getAttribute("aria-valuetext")).toBe("0:05.2 of 0:10.0"));
    act(() => slider.focus());
    await userEvent.keyboard("{ArrowRight}");
    await waitFor(() => expect(asked().at(-1)).toMatchObject({ action: "seek", tour: "A1" }));
    expect(asked().at(-1)?.time).toBeCloseTo(5.3);
    // The stop it passes is marked.
    expect(screen.getByRole("button", { name: /^Stop 2/ }).getAttribute("aria-current")).toBe("step");
  });

  it("pauses and goes to the start at once, however long the engine takes", async () => {
    const { engine, asked } = await open();
    act(() => {
      show3dView(engine, { tour: { handle: "A1", playing: true, duration: 10, look: "camera", keys: [] } });
      engine.emitCamera3d(fakeCamera3d({ tourTime: 5.2 }));
    });
    let answer = () => {};
    const held = new Promise<void>((done) => {
      answer = done;
    });
    const ext = engine.ext.bind(engine);
    engine.ext = (async (...args: Parameters<typeof ext>) => {
      const reply = await ext(...args);
      await held;
      return reply;
    }) as typeof ext;
    await userEvent.click(await button("Pause"));
    await button("Play");
    const slider = screen.getByRole("slider", { name: "Moment of the tour" });
    act(() => slider.focus());
    await userEvent.keyboard("{Home}");
    const text = () => slider.getAttribute("aria-valuetext");
    expect(text()).toBe("0:00.0 of 0:10.0");
    expect(asked().at(-1)).toMatchObject({ action: "seek", time: 0 });
    await act(async () => answer());
    // The answer comes before the picture: nothing jumps back meanwhile.
    expect(text()).toBe("0:00.0 of 0:10.0");
    act(() => {
      show3dView(engine, { tour: { handle: "A1", playing: false, duration: 10, look: "camera", keys: [] } });
      engine.emitCamera3d(fakeCamera3d({ tourTime: 0.4 }));
    });
    // From then on the engine says where it is.
    expect(text()).toBe("0:00.4 of 0:10.0");
  });

  it("changes stops with the keyboard and with the buttons", async () => {
    const { ran } = await open();
    const second = await button(/^Stop 2/);
    act(() => second.focus());
    await userEvent.keyboard("{Alt>}{ArrowUp}{/Alt}");
    await waitFor(() =>
      expect(ran("model3d.tour.movestop")).toEqual([{ tour: "A1", stop: 2, to: 1, check: false }]),
    );
    await userEvent.click(second);
    await userEvent.click(await button("Later"));
    await waitFor(() => expect(ran("model3d.tour.movestop").at(-1)).toMatchObject({ stop: 2, to: 3 }));
    await userEvent.click(await button(/^Stop 1/));
    const seconds = await screen.findByLabelText("Seconds to the next");
    await userEvent.clear(seconds);
    await userEvent.type(seconds, "8");
    await waitFor(() =>
      expect(ran("model3d.tour.editstop")).toContainEqual({ tour: "A1", stop: 1, seconds: 8, check: false }),
    );
    await userEvent.click(await button("Add the view after stop 1"));
    await waitFor(() =>
      expect(ran("model3d.tour.addstop")).toEqual([{ tour: "A1", after: 1, check: false }]),
    );
    const third = await button(/^Stop 3/);
    act(() => third.focus());
    await userEvent.keyboard("{Delete}");
    await waitFor(() =>
      expect(ran("model3d.tour.deletestop")).toEqual([{ tour: "A1", stop: 3, check: false }]),
    );
  });

  it("says what is in the way and corrects it with the command of the finding", async () => {
    let fixed = false;
    const { ran, asked } = await open({
      "model3d.tour.check": () => (fixed ? { ok: true, findings: [] } : { ok: false, findings: [FINDING] }),
      "model3d.tour.route": () => {
        fixed = true;
        return { handle: "A1", ok: true, findings: [] };
      },
    });
    await screen.findByText("Between stops 1 and 2 the camera goes through wall W1.");
    await userEvent.click(await button("See it"));
    expect(asked()).toContainEqual({ action: "seek", tour: "A1", time: 2.5 });
    await userEvent.click(await button("Go round it"));
    await screen.findByText("Nothing is in the way of the camera.", {}, { timeout: 5000 });
    expect(ran("model3d.tour.route")).toEqual([{ tour: "A1", stop: 1, check: false }]);
  });

  it("records a walk", async () => {
    const { engine, asked, ran } = await open({ "model3d.tour.record": { handle: "A1" } });
    await userEvent.click(await button("Record a walk"));
    await waitFor(() => expect(asked()).toContainEqual({ action: "record" }));
    show3dView(engine, { recording: true });
    await userEvent.click(await button("Stop and keep the walk"));
    await waitFor(() => expect(ran("model3d.tour.record")).toHaveLength(1));
    expect(ran("model3d.tour.record")[0]).toMatchObject({
      metres: true,
      samples: [[0, 0, 0, 1.6, 0, 0, 74]],
    });
  });

  it("opens the video choices in sight and never scrolls sideways", async () => {
    const { dialog } = await open();
    await userEvent.click(await button("Make a video"));
    await screen.findByTestId("video-summary");
    // The button that starts it is in sight at once.
    const start = await button("Export the video");
    await waitFor(() =>
      expect(start.getBoundingClientRect().bottom).toBeLessThanOrEqual(dialog.getBoundingClientRect().bottom),
    );
    for (const e of [dialog, ...dialog.querySelectorAll("*")]) {
      if (/auto|scroll/.test(getComputedStyle(e).overflowX))
        expect(e.scrollWidth, e.className).toBeLessThanOrEqual(e.clientWidth);
    }
  });

  it("stays usable when small, and keeps inside a narrow window", async () => {
    const { dialog } = await open();
    await userEvent.click(await button("Make small to see the view"));
    expect(within(dialog).getByRole("button", { name: "Play" })).toBeDefined();
    expect(screen.queryByRole("list", { name: "Stops" })).toBeNull();
    await page.viewport(390, 700);
    await waitFor(() => {
      const r = dialog.getBoundingClientRect();
      expect(r.left).toBeGreaterThanOrEqual(0);
      expect(r.right).toBeLessThanOrEqual(390);
      expect(r.bottom).toBeLessThanOrEqual(700);
    });
    cleanup();
  });
});

describe("videos of a tour", () => {
  it("makes one at 1080p and 30 images a second, tells how far it is and can stop it", async () => {
    const { dialog } = await open();
    vi.stubGlobal("showSaveFilePicker", undefined);
    await userEvent.click(await button("Make a video"));
    await waitFor(() =>
      expect(screen.getByTestId("video-summary").textContent).toContain("1920 × 1080 pixels, 300 images"),
    );
    const start = await button("Export the video");
    await waitFor(() => expect(start).toHaveProperty("disabled", false));
    await userEvent.click(start);
    await waitFor(() => expect(videos).toHaveLength(1));
    expect(videos[0]?.options).toMatchObject({
      tour: "A1",
      width: 1920,
      height: 1080,
      fps: 30,
      picture: "view",
      parts: { contact: false, glow: false },
      motionBlur: 0,
    });
    act(() => videos[0]?.progress({ state: "rendering", done: 120, remainingMs: 65_000 }));
    await within(dialog).findByText(/Image 120 of 300/);
    // It waits, and goes on where it was.
    await userEvent.click(await button("Pause"));
    await within(dialog).findByText(/Paused at image 120 of 300/);
    await userEvent.click(await button("Resume"));
    await within(dialog).findByText(/Image 120 of 300/);
    await userEvent.click(await button("Cancel"));
    await waitFor(() => expect(videos[0]?.cancelled).toBe(true));
    vi.unstubAllGlobals();
  });

  it("makes the kind of file that was chosen, or says before the start that it cannot", async () => {
    const { dialog } = await open();
    vi.stubGlobal("showSaveFilePicker", undefined);
    await userEvent.click(await button("Make a video"));
    await within(dialog).findByText(/MP4 \(H\.264\)/);
    const pick = async (label: string, option: string) => {
      await userEvent.click(within(dialog).getByRole("combobox", { name: label }));
      await userEvent.click(await screen.findByRole("option", { name: option }));
    };
    await pick("File type", "WebM");
    await within(dialog).findByText(/WebM \(VP9\)/);
    await pick("Images a second", "60");
    const why = await within(dialog).findByText(
      "This browser cannot make WebM like this. Choose MP4, a smaller size or fewer images a second.",
    );
    expect(why.getAttribute("role")).toBe("alert");
    expect(await button("Export the video")).toHaveProperty("disabled", true);
    await pick("Images a second", "30");
    const start = await button("Export the video");
    await waitFor(() => expect(start).toHaveProperty("disabled", false));
    await userEvent.click(start);
    await waitFor(() => expect(videos).toHaveLength(1));
    expect(videos[0]?.options).toMatchObject({ container: "webm", fps: 30, width: 1920, height: 1080 });
    act(() => videos[0]?.finish());
    vi.unstubAllGlobals();
  });

  it("keeps what is made when it is stopped before its end", async () => {
    const { dialog } = await open();
    vi.stubGlobal("showSaveFilePicker", undefined);
    await userEvent.click(await button("Make a video"));
    const start = await button("Export the video");
    await waitFor(() => expect(start).toHaveProperty("disabled", false));
    await userEvent.click(start);
    await waitFor(() => expect(videos).toHaveLength(1));
    expect(screen.queryByRole("button", { name: "Stop here and keep it" })).toBeNull();
    act(() => videos[0]?.progress({ state: "rendering", done: 90, remainingMs: 65_000 }));
    await userEvent.click(await button("Stop here and keep it"));
    await within(dialog).findByText(/1920 × 1080, 90 images/);
    expect(videos[0]?.stopped).toBe(true);
    // What was made stands over the choices, with what one does with it.
    const [get, again] = [await button("Download"), await button("Export the video")];
    expect(get.compareDocumentPosition(again) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    vi.unstubAllGlobals();
  });

  it("says what each quality leaves out and how long it takes here, from images really made", async () => {
    // Five images a second and 15 seconds to begin: 300 take 75.
    cost.answer = {
      frames: 300,
      seconds: 10,
      frameMs: 200,
      startMs: 15_000,
      totalMs: 75_000,
      device: "Card",
    };
    const { dialog } = await open();
    await userEvent.click(await button("Make a video"));
    const summary = await screen.findByTestId("video-summary");
    await waitFor(() => expect(summary.textContent).toContain("About 75 sec to make"), { timeout: 5000 });
    expect(cost.asked).toHaveLength(1);
    expect(cost.asked[0]).toMatchObject({ tour: "A1", width: 1920, picture: "view", motionBlur: 0 });
    expect(within(dialog).getByText(/Without dark corners, glow, motion blur/)).toBeDefined();
    // A draft is smaller; what the other takes stays in the list.
    const quality = await screen.findByRole("combobox", { name: "Quality" });
    await userEvent.click(quality);
    await screen.findByRole("option", { name: "Fast, about 75 sec" });
    await userEvent.click(await screen.findByRole("option", { name: "Draft" }));
    await within(dialog).findByText(/Without patterns of materials, shadows/);
    await waitFor(() => expect(summary.textContent).toContain("1280 × 720 pixels, 300 images"));
    await waitFor(() => expect(cost.asked).toHaveLength(2), { timeout: 5000 });
    expect(cost.asked[1]).toMatchObject({ width: 1280, parts: { shadows: false, patterns: false } });
    // The fine choices are out of the way until they are asked for.
    const fine = await screen.findByRole("combobox", { name: "File quality", hidden: true });
    expect(fine.checkVisibility()).toBe(false);
    await userEvent.click(within(dialog).getByText("More"));
    await waitFor(() => expect(fine.checkVisibility()).toBe(true));
    // Known once, a step is not measured again.
    await userEvent.click(quality);
    await userEvent.click(await screen.findByRole("option", { name: /^Fast/ }));
    await new Promise((resolve) => setTimeout(resolve, 1000));
    expect(cost.asked).toHaveLength(2);
  });

  it("says why no time can be told, and makes the video all the same", async () => {
    const { VideoError } = await import("@bidcad/engine-client");
    cost.error = new VideoError("gpu", "device lost 42");
    await open();
    vi.stubGlobal("showSaveFilePicker", undefined);
    await userEvent.click(await button("Make a video"));
    const why = await screen.findByTestId("video-no-time", {}, { timeout: 5000 });
    expect(why.textContent).toMatch(/graphics card could not make the first images. You can still export/);
    // The panel has plain words, the history what really happened.
    expect(why.textContent).not.toContain("device lost");
    const history = screen.getByRole("log", { name: "Command history", hidden: true });
    expect(history.textContent).toContain("device lost 42");
    expect(screen.getByTestId("video-summary").textContent).not.toContain("to make");
    // Images that take no time tell none either: another step is tried again.
    cost.answer = { frames: 300, seconds: 10, frameMs: 0, startMs: 0, totalMs: 0, device: "Card" };
    await userEvent.click(await screen.findByRole("combobox", { name: "Quality" }));
    await userEvent.click(await screen.findByRole("option", { name: "Draft" }));
    await screen.findByText(/making a few images first did not work/, {}, { timeout: 5000 });
    await userEvent.click(await button("Export the video"));
    await waitFor(() => expect(videos).toHaveLength(1));
  });

  it("says how long a realistic one takes before it begins", async () => {
    cost.answer = { frames: 300, seconds: 10, frameMs: 2000, startMs: 0, totalMs: 600_000, device: "Card" };
    await open();
    vi.stubGlobal("showSaveFilePicker", undefined);
    await userEvent.click(await button("Make a video"));
    await userEvent.click(await screen.findByRole("combobox", { name: "Quality" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Realistic/ }));
    // It has the same choices as the others, and what makes it.
    await userEvent.click(screen.getByText("More"));
    for (const name of ["Motion blur", "Make with"]) await screen.findByRole("combobox", { name });
    expect(screen.queryByRole("combobox", { name: "Realistic quality" })).toBeNull();
    const start = await button("Export the video");
    await waitFor(() => expect(start).toHaveProperty("disabled", false));
    await userEvent.click(start);
    await screen.findByText(/It will take about .*300 images, 2 s each/);
    expect(cost.asked.filter((o) => o.picture === "realistic")).toHaveLength(1);
    expect(videos).toHaveLength(0);
    await userEvent.click(await button("Start"));
    await waitFor(() => expect(videos).toHaveLength(1));
    expect(videos[0]?.options).toMatchObject({ picture: "realistic", samples: 2, motionBlur: 0.5 });
    act(() => videos[0]?.fail("The card was lost."));
    await screen.findByText(/The card was lost/);
    vi.unstubAllGlobals();
  });
});
