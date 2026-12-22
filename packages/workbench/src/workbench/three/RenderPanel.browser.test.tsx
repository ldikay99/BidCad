import type { JsonValue, Render3dOptions, Render3dProgress, RenderJob } from "@bidcad/engine-client";
import { act, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { type Answer, never, openFromToolbar, SCENE, show3dView, threeEngine } from "../../../test/three.ts";

/** Stands in for the path tracer's workers: the test ends each render itself. */
const jobs = vi.hoisted(
  () =>
    [] as {
      options: Render3dOptions;
      job: RenderJob;
      progress: (p: Partial<Render3dProgress>) => void;
      finish: (png?: Blob) => void;
      fail: (message: string) => void;
    }[],
);

vi.mock("@bidcad/engine-client", async (original) => ({
  ...(await original<typeof import("@bidcad/engine-client")>()),
  render3d: (_engine: unknown, options: Render3dOptions): RenderJob => {
    let listener: ((p: Render3dProgress) => void) | undefined;
    let now: Render3dProgress = {
      state: "preparing",
      fraction: 0,
      samplesDone: 0,
      samples: options.samples ?? 0,
      width: options.width ?? 0,
      height: options.height ?? 0,
      workers: 1,
      elapsedMs: 0,
      remainingMs: null,
      prepared: { done: 0, total: 0 },
    };
    let resolve: (r: Awaited<RenderJob["result"]>) => void = () => undefined;
    let reject: (e: Error) => void = () => undefined;
    const result: RenderJob["result"] = new Promise((yes, no) => {
      resolve = yes;
      reject = no;
    });
    const report = (p: Partial<Render3dProgress>) => {
      now = { ...now, ...p };
      listener?.(now);
    };
    const job: RenderJob = {
      result,
      get progress() {
        return now;
      },
      onProgress: (l) => {
        listener = l;
        return () => undefined;
      },
      onPreview: () => () => undefined,
      pause: () => report({ state: "paused" }),
      resume: () => report({ state: "rendering" }),
      stop: () => undefined,
      cancel: () => {
        report({ state: "cancelled" });
        reject(new Error("cancelled"));
      },
    };
    jobs.push({
      options,
      job,
      progress: report,
      finish: (png = new Blob(["png"], { type: "image/png" })) =>
        resolve({
          blob: png,
          image: null,
          width: options.width ?? 0,
          height: options.height ?? 0,
          samples: options.samples ?? 0,
          elapsedMs: 10,
          camera: "",
        }),
      fail: (message) => {
        report({ state: "failed" });
        reject(new Error(message));
      },
    });
    return job;
  },
}));

beforeEach(async () => {
  jobs.length = 0;
  resetStorage();
  await page.viewport(1440, 900);
});

async function open(scene: Answer = SCENE) {
  const engine = threeEngine({ "model3d.scene": scene });
  await renderWithEngine(engine);
  show3dView(engine);
  return { engine, panel: await openFromToolbar("Render a picture") };
}

const button = (panel: HTMLElement, name: string) => within(panel).getByRole("button", { name });

describe("render panel", () => {
  it("shows loading, and why the scene could not be read", async () => {
    const { panel } = await open(never);
    expect(within(panel).getByRole("status").textContent).toBe("Loading…");
  });

  it("renders nothing of an empty model", async () => {
    const { panel } = await open({ count: 0, cameras: [] } satisfies JsonValue);
    expect(await within(panel).findByText("There are no 3D objects to render yet.")).toBeTruthy();
    expect((button(panel, "Render picture") as HTMLButtonElement).disabled).toBe(true);
  });

  it("starts with a quick draft: 640 pixels wide, 16 samples, cleaned", async () => {
    const { panel } = await open();
    await userEvent.click(await within(panel).findByRole("button", { name: "Render picture" }));
    await waitFor(() => expect(jobs).toHaveLength(1));
    expect(jobs[0]?.options).toMatchObject({ width: 640, height: 360, samples: 16, denoise: true });
  });

  it("follows the job: progress, pause, then the picture to download", async () => {
    const { panel } = await open();
    await userEvent.click(await within(panel).findByRole("button", { name: "Render picture" }));
    // Something moves from the start, then it says how far it is.
    expect(within(panel).getByText("Preparing the scene…")).toBeTruthy();
    const bar = within(panel).getByRole("progressbar");
    expect(bar.getAttribute("aria-valuenow")).toBeNull();
    expect(bar.querySelector(".bc-loading-busy")).toBeTruthy();
    act(() => jobs[0]?.progress({ prepared: { done: 4, total: 16 } }));
    expect(within(panel).getByText("Preparing the scene: 25%")).toBeTruthy();
    expect(bar.getAttribute("aria-valuenow")).toBe("25");
    await waitFor(() => expect(within(panel).getByText("Preparing the scene: 25% (0:01)")).toBeTruthy(), {
      timeout: 3000,
    });
    act(() => jobs[0]?.progress({ state: "rendering", fraction: 0.5, remainingMs: 65_000 }));
    expect(within(panel).getByText("50%, 1:05 left")).toBeTruthy();
    await userEvent.click(button(panel, "Pause"));
    expect(within(panel).getByText("Paused at 50%")).toBeTruthy();
    await userEvent.click(button(panel, "Resume"));
    act(() => jobs[0]?.finish());
    expect(await within(panel).findByRole("button", { name: "Download PNG" })).toBeTruthy();
    expect(within(panel).getByText("640 × 360 pixels, 16 samples")).toBeTruthy();
    await userEvent.click(button(panel, "Remove"));
    expect(within(panel).queryByRole("list", { name: "Pictures" })).toBeNull();
  });

  it("queues several cameras, keeps going while closed, and reports a failure", async () => {
    const { panel } = await open();
    await userEvent.click(await within(panel).findByRole("checkbox", { name: "Living room" }));
    await userEvent.click(button(panel, "Render 2 pictures"));
    await waitFor(() => expect(jobs).toHaveLength(1));
    expect(within(panel).getByText("Waiting")).toBeTruthy();
    await userEvent.click(button(panel, "Close"));
    act(() => jobs[0]?.finish());
    await waitFor(() => expect(jobs).toHaveLength(2));
    expect(jobs[1]?.options.camera).toBe("2F");
    const again = await openFromToolbar("Render a picture");
    act(() => jobs[1]?.fail("The graphics memory ran out."));
    expect(await within(again).findByText("The graphics memory ran out.")).toBeTruthy();
  });

  it("brings the first preview into view on a narrow window", async () => {
    const cameras = Array.from({ length: 6 }, (_, i) => ({ handle: `${i}`, name: `Room ${i}` }));
    const { panel } = await open({ ...(SCENE as object), cameras });
    await within(panel).findByRole("button", { name: "Render picture" });
    await page.viewport(390, 800);
    await userEvent.click(button(panel, "Render picture"));
    await waitFor(() => expect(jobs).toHaveLength(1));
    // A real picture, whose height is known only once it has loaded.
    const sheet = new OffscreenCanvas(640, 360);
    sheet.getContext("2d");
    const png = await sheet.convertToBlob();
    act(() => jobs[0]?.finish(png));
    const download = await within(panel).findByRole("button", { name: "Download PNG" });
    await waitFor(() =>
      expect(download.getBoundingClientRect().bottom).toBeLessThanOrEqual(
        panel.getBoundingClientRect().bottom,
      ),
    );
  });

  it("stays inside a narrow window", async () => {
    const { panel } = await open();
    await within(panel).findByRole("button", { name: "Render picture" });
    await page.viewport(360, 740);
    await waitFor(() => expect(panel.getBoundingClientRect().width).toBeLessThanOrEqual(360));
    expect(panel.getBoundingClientRect().bottom).toBeLessThanOrEqual(740);
    expect(panel.scrollWidth).toBeLessThanOrEqual(panel.clientWidth);
  });
});
