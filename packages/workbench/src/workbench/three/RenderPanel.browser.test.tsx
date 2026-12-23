import {
  CardShelf,
  type JsonValue,
  type PictureJob,
  type PictureOptions,
  type Render3dProgress,
  type RenderDevice,
} from "@bidcad/engine-client";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "vitest/browser";
import "../../../test/styles.ts";
import { DIALOG_TIMEOUT, resetStorage } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { type Answer, never, openFromToolbar, SCENE, show3dView, threeEngine } from "../../../test/three.ts";

/** Stands in for the path tracers (card and processor): the test ends each render itself. */
const jobs = vi.hoisted(
  () =>
    [] as {
      options: PictureOptions;
      job: PictureJob;
      madeOn: (d: RenderDevice) => void;
      progress: (p: Partial<Render3dProgress>) => void;
      finish: (png?: Blob) => void;
      fail: (message: string) => void;
      preview: (image: ImageBitmap) => void;
    }[],
);

vi.mock("@bidcad/engine-client", async (original) => ({
  ...(await original<typeof import("@bidcad/engine-client")>()),
  estimateRender3d: async () => ({
    totalMs: 90_000,
    preparingMs: 0,
    tracingMs: 90_000,
    finishingMs: 0,
    fromRenders: false,
  }),
  renderPicture: (_engine: unknown, options: PictureOptions): PictureJob => {
    let listener: ((p: Render3dProgress) => void) | undefined;
    let previewListener: Parameters<PictureJob["onPreview"]>[0] | undefined;
    let deviceListener: ((d: RenderDevice) => void) | undefined;
    let device: RenderDevice | null = null;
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
    let resolve: (r: Awaited<PictureJob["result"]>) => void = () => undefined;
    let reject: (e: Error) => void = () => undefined;
    const result: PictureJob["result"] = new Promise((yes, no) => {
      resolve = yes;
      reject = no;
    });
    const report = (p: Partial<Render3dProgress>) => {
      now = { ...now, ...p };
      listener?.(now);
    };
    const job: PictureJob = {
      result,
      get progress() {
        return now;
      },
      get device() {
        return device;
      },
      onDevice: (l) => {
        deviceListener = l;
        if (device) l(device);
        return () => undefined;
      },
      onProgress: (l) => {
        listener = l;
        return () => undefined;
      },
      onPreview: (l) => {
        previewListener = l;
        return () => undefined;
      },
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
      madeOn: (d) => {
        device = d;
        deviceListener?.(d);
      },
      progress: report,
      preview: (image) =>
        previewListener?.({ image } as Parameters<Parameters<PictureJob["onPreview"]>[0]>[0]),
      finish: (png = new Blob(["png"], { type: "image/png" })) =>
        resolve({
          blob: png,
          image: null,
          width: options.width ?? 0,
          height: options.height ?? 0,
          samples: options.samples ?? 0,
          elapsedMs: 10,
          camera: "",
          view: null,
          grade: "",
          light: null,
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
  localStorage.removeItem("bidcad:render");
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
    expect(jobs[0]?.options).toMatchObject({
      width: 640,
      height: 360,
      samples: 16,
      processorSamples: 8,
      denoise: true,
    });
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
    localStorage.setItem(
      "bidcad:render",
      JSON.stringify({
        version: 1,
        state: {
          shape: "custom",
          saved: [{ id: "a", name: "A rather long name for a size", width: 4000, height: 3000 }],
        },
      }),
    );
    const { panel } = await open();
    await within(panel).findByRole("button", { name: "Render picture" });
    await page.viewport(360, 740);
    await waitFor(() => expect(panel.getBoundingClientRect().width).toBeLessThanOrEqual(360));
    expect(panel.getBoundingClientRect().bottom).toBeLessThanOrEqual(740);
    expect(panel.scrollWidth).toBeLessThanOrEqual(panel.clientWidth);
  });

  const shape = (panel: HTMLElement, name: string) => within(panel).getByRole("radio", { name });
  const choose = async (panel: HTMLElement, list: string, option: string) => {
    await userEvent.click(within(panel).getByRole("combobox", { name: list }));
    await userEvent.click(await screen.findByRole("option", { name: option }));
  };
  const frame = () => screen.queryByTestId("render-frame");
  const ready = async (panel: HTMLElement) => {
    await within(panel).findByRole("button", { name: "Render picture" });
  };

  it("renders the chosen shape, turned or not, with the pixels written out", async () => {
    const { panel } = await open();
    await ready(panel);
    await userEvent.click(shape(panel, "Vertical, 9:16"));
    await choose(panel, "Size", "1080p (1080 × 1920)");
    expect(within(panel).getByTestId("render-pixels").textContent).toBe("1080 × 1920 pixels, 2.1 MP");
    await userEvent.click(button(panel, "Turn the shape round"));
    expect(shape(panel, "Horizontal, 16:9").getAttribute("aria-checked")).toBe("true");
    await userEvent.click(shape(panel, "Portrait, 4:5"));
    await userEvent.click(button(panel, "Render picture"));
    await waitFor(() => expect(jobs).toHaveLength(1));
    expect(jobs[0]?.options).toMatchObject({ width: 1080, height: 1350 });
  });

  it("offers paper by dots per inch and refuses, in plain words, what does not fit", async () => {
    const { panel } = await open();
    await ready(panel);
    await userEvent.click(shape(panel, "A3, landscape"));
    await choose(panel, "Size", "150 dpi (2480 × 1754)");
    expect((button(panel, "Render picture") as HTMLButtonElement).disabled).toBe(false);
    await choose(panel, "Size", "300 dpi (4961 × 3508), too large here");
    expect(within(panel).getByRole("alert").textContent).toContain(
      "The largest picture of this shape here is",
    );
    expect((button(panel, "Render picture") as HTMLButtonElement).disabled).toBe(true);
    await userEvent.click(within(panel).getByRole("button", { name: /^Use \d+ × \d+$/ }));
    expect(shape(panel, "Custom, your size").getAttribute("aria-checked")).toBe("true");
    expect((button(panel, "Render picture") as HTMLButtonElement).disabled).toBe(false);
  });

  it("keeps own sizes with a name: use, rename, delete", async () => {
    const { panel } = await open();
    await ready(panel);
    await userEvent.click(shape(panel, "Custom, your size"));
    const width = within(panel).getByLabelText("Width (pixels)");
    await userEvent.clear(width);
    await userEvent.type(width, "2000");
    await userEvent.type(within(panel).getByRole("textbox", { name: "Name for this size" }), "Poster{Enter}");
    const list = within(panel).getByRole("list", { name: "My sizes" });
    await userEvent.click(shape(panel, "Square, 1:1"));
    await userEvent.click(within(list).getByRole("button", { name: "Poster 2000 × 900" }));
    expect(within(panel).getByTestId("render-pixels").textContent).toContain("2000 × 900 pixels");

    await userEvent.click(within(list).getByRole("button", { name: "Rename Poster" }));
    const field = within(list).getByRole("textbox", { name: "New name of Poster" });
    // Escape gives up the name, not the palette.
    await userEvent.type(field, "x{Escape}");
    expect(within(list).getByRole("button", { name: "Poster 2000 × 900" })).toBeTruthy();
    await userEvent.click(within(list).getByRole("button", { name: "Rename Poster" }));
    await userEvent.clear(within(list).getByRole("textbox", { name: "New name of Poster" }));
    await userEvent.type(within(list).getByRole("textbox", { name: "New name of Poster" }), "Flyer{Enter}");
    await userEvent.click(within(list).getByRole("button", { name: "Delete Flyer" }));
    expect(within(panel).queryByRole("list", { name: "My sizes" })).toBeNull();
  });

  it("frames the picture in the middle of the view, without taking the pointer", async () => {
    const { panel } = await open();
    await ready(panel);
    const layer = await screen.findByTestId("render-frame-layer", {}, { timeout: DIALOG_TIMEOUT });
    const canvas = screen.getByTestId("canvas-host").getBoundingClientRect();
    const box = () => frame()?.getBoundingClientRect() as DOMRect;
    const lies = async (ratio: number) =>
      waitFor(() => {
        const wide = ratio >= canvas.width / canvas.height - 0.01;
        if (wide) expect(box().width).toBeCloseTo(canvas.width, 0);
        else expect(box().height).toBeCloseTo(canvas.height, 0);
        expect(box().left + box().width / 2).toBeCloseTo(canvas.left + canvas.width / 2, 0);
        expect(box().width / box().height).toBeCloseTo(ratio, 1);
        expect(box().top + box().height / 2).toBeCloseTo(canvas.top + canvas.height / 2, 0);
      });
    // The layer covers the canvas exactly, and nothing in it can be hit.
    expect(layer.getBoundingClientRect().toJSON()).toEqual(canvas.toJSON());
    expect(getComputedStyle(layer).pointerEvents).toBe("none");
    await lies(16 / 9);
    await userEvent.click(shape(panel, "Wide, 21:9"));
    await lies(21 / 9);
    await userEvent.click(shape(panel, "Vertical, 9:16"));
    await lies(9 / 16);
    expect(within(panel).getByText(/What is dimmed at the sides stays out/)).toBeTruthy();
    await userEvent.click(shape(panel, "As on screen, the view"));
    await lies(canvas.width / canvas.height);
    expect(within(panel).getByText("The picture is what the view shows.")).toBeTruthy();

    expect(layer.querySelectorAll("[data-third]")).toHaveLength(0);
    await userEvent.click(within(panel).getByRole("checkbox", { name: "Thirds lines in the view" }));
    expect(layer.querySelectorAll("[data-third]")).toHaveLength(4);

    await userEvent.click(within(panel).getByRole("checkbox", { name: "Living room" }));
    await userEvent.click(within(panel).getByRole("checkbox", { name: "Current view" }));
    expect(frame()).toBeNull();
    await userEvent.click(within(panel).getByRole("checkbox", { name: "Current view" }));
    expect(frame()).not.toBeNull();
    await userEvent.click(button(panel, "Close"));
    expect(screen.queryByTestId("render-frame-layer")).toBeNull();
  });

  it("makes itself small to show the frame, and can still turn the shape and render", async () => {
    const { panel } = await open();
    await ready(panel);
    await page.viewport(390, 800);
    const tall = panel.getBoundingClientRect().height;
    await userEvent.click(button(panel, "Make small to see the frame"));
    expect(panel.getBoundingClientRect().height).toBeLessThan(tall / 3);
    expect(within(panel).getByText("Horizontal, 640 × 360")).toBeTruthy();
    await userEvent.click(button(panel, "Turn the shape round"));
    expect(within(panel).getByText("Vertical, 360 × 640")).toBeTruthy();
    await userEvent.click(button(panel, "Render picture"));
    await waitFor(() => expect(jobs).toHaveLength(1));
    expect(jobs[0]?.options).toMatchObject({ width: 360, height: 640 });
    // Rendering opens it again to show how far it is.
    expect(within(panel).getByRole("progressbar")).toBeTruthy();
  });

  it("saves the picture as PNG, JPEG or WebP without rendering again", async () => {
    const saved: { name: string; type: string }[] = [];
    const urls = vi.spyOn(URL, "createObjectURL");
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
      this: HTMLAnchorElement,
    ) {
      const at = urls.mock.results.findIndex((r) => r.value === this.href);
      const written = urls.mock.calls[at]?.[0];
      saved.push({ name: this.download, type: written instanceof Blob ? written.type : "" });
    });
    const { panel } = await open();
    await userEvent.click(await within(panel).findByRole("button", { name: "Render picture" }));
    await waitFor(() => expect(jobs).toHaveLength(1));
    const sheet = new OffscreenCanvas(64, 36);
    sheet.getContext("2d");
    const png = await sheet.convertToBlob();
    act(() => jobs[0]?.finish(png));
    await userEvent.click(await within(panel).findByRole("button", { name: "Download PNG" }));
    expect(within(panel).getByText(/^About .+ kB$/)).toBeTruthy();
    for (const [type, button_] of [
      ["JPEG", "Download JPEG"],
      ["WebP", "Download WebP"],
    ] as const) {
      await choose(panel, "File type", type);
      await waitFor(() => expect((button(panel, button_) as HTMLButtonElement).disabled).toBe(false), {
        timeout: 15_000,
      });
      expect(within(panel).getByRole("slider", { name: "File quality" })).toBeTruthy();
      await userEvent.click(button(panel, button_));
    }
    expect(saved).toEqual([
      { name: "Current view.png", type: "image/png" },
      { name: "Current view.jpg", type: "image/jpeg" },
      { name: "Current view.webp", type: "image/webp" },
    ]);
    expect(jobs).toHaveLength(1);
    click.mockRestore();
    urls.mockRestore();
  });

  it("makes the picture with what was chosen, and says what is working and why", async () => {
    const { panel } = await open();
    await ready(panel);
    await userEvent.click(button(panel, "Render picture"));
    await waitFor(() => expect(jobs).toHaveLength(1));
    expect(jobs[0]?.options.device).toBe("auto");
    expect(jobs[0]?.options.keep).toBeInstanceOf(CardShelf);
    const row = within(panel).getByRole("listitem", { name: "Current view" });
    expect(within(row).queryByText(/Graphics card|Processor/)).toBeNull();
    act(() => jobs[0]?.madeOn({ on: "card", card: "maker model" }));
    expect(within(row).getByText("Graphics card: maker model")).toBeTruthy();
    // The card gives up half way.
    act(() => jobs[0]?.madeOn({ on: "processor", why: "the graphics card stopped\n - while copying" }));
    const said = within(row).getByRole("status");
    expect(said.textContent).toContain("the processor goes on with it. That takes longer");
    expect(within(said).getByText("Reason: the graphics card stopped")).toBeTruthy();
    expect(within(row).getByRole("button", { name: "Cancel" })).toBeTruthy();
    act(() => jobs[0]?.finish());
    expect(await within(panel).findByRole("button", { name: "Download PNG" })).toBeTruthy();
    expect(
      within(row).getByText("Processor. The graphics card could not be used: the graphics card stopped"),
    ).toBeTruthy();

    await choose(panel, "Make with", "Processor");
    await userEvent.click(button(panel, "Render picture"));
    await waitFor(() => expect(jobs).toHaveLength(2));
    expect(jobs[1]?.options.device).toBe("processor");
    // The same place keeps the scene for both.
    expect(jobs[1]?.options.keep).toBe(jobs[0]?.options.keep);
    act(() => jobs[1]?.madeOn({ on: "processor", why: "" }));
    expect(within(panel).getByText("Processor", { selector: "li p" })).toBeTruthy();
    cleanup();
    const again = await open();
    await ready(again.panel);
    expect(within(again.panel).getByRole("combobox", { name: "Make with" }).textContent).toBe("Processor");
  });

  it("frees the card when the model changes or the drawing closes, not when the view moves", async () => {
    const drop = vi.spyOn(CardShelf.prototype, "drop");
    const { engine, panel } = await open();
    await ready(panel);
    await userEvent.click(button(panel, "Render picture"));
    await waitFor(() => expect(jobs).toHaveLength(1));
    drop.mockClear();
    const did = (id: string) =>
      act(() => {
        engine.pushDelta({
          committed: [{ kind: "execute", id, params: {}, pickfirst: [], snapshot: false }],
        });
      });
    did("view3d.standard");
    did("zoom");
    expect(drop).not.toHaveBeenCalled();
    did("model3d.add");
    expect(drop).toHaveBeenCalledTimes(1);
    act(() => {
      engine.pushDelta({ docs: [], activeDoc: null });
    });
    expect(drop.mock.calls.length).toBeGreaterThan(1);
    drop.mockRestore();
  });

  it("says how long the processor will take before it starts, and labels the preview", async () => {
    const { panel } = await open();
    await ready(panel);
    const soon = /^It will take about .+ with the processor\.$/;
    expect(within(panel).queryByText(soon)).toBeNull();
    await choose(panel, "Make with", "Processor");
    expect(await within(panel).findByText(soon)).toBeTruthy();
    await userEvent.click(button(panel, "Render picture"));
    await waitFor(() => expect(jobs).toHaveLength(1));
    const image = await createImageBitmap(new ImageData(8, 6));
    act(() => jobs[0]?.preview(image));
    expect(within(panel).getByText("Preview", { selector: "figcaption" })).toBeTruthy();
    act(() => jobs[0]?.finish());
    await within(panel).findByRole("button", { name: "Download PNG" });
    expect(within(panel).queryByText("Preview", { selector: "figcaption" })).toBeNull();
  });

  it("remembers the choices for the next time", async () => {
    const first = await open();
    await ready(first.panel);
    await userEvent.click(shape(first.panel, "Classic, 4:3"));
    await choose(first.panel, "Size", "720p (960 × 720)");
    await choose(first.panel, "Quality", "Good");
    cleanup();
    const { panel } = await open();
    await ready(panel);
    expect(shape(panel, "Classic, 4:3").getAttribute("aria-checked")).toBe("true");
    expect(within(panel).getByTestId("render-pixels").textContent).toContain("960 × 720");
    expect(within(panel).getByRole("combobox", { name: "Quality" }).textContent).toBe("Good");
  });
});
