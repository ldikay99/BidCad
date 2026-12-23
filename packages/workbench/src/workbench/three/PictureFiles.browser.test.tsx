import type { FileOptions, PictureOptions } from "@bidcad/engine-client";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import "../../../test/styles.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { openFromToolbar, show3dView, threeEngine } from "../../../test/three.ts";
import {
  browserHistory,
  IN_ALL,
  type PastPicture,
  PER_DRAWING,
  pastPicture,
  surplus,
} from "./pictureHistory.ts";

const seen = vi.hoisted(() => ({ made: [] as PictureOptions[], files: [] as FileOptions[] }));

vi.mock("@bidcad/engine-client", async (original) => ({
  ...(await original<typeof import("@bidcad/engine-client")>()),
  // Every picture is finished at once.
  renderPicture: (_: unknown, options: PictureOptions) => {
    seen.made.push(options);
    const png = new OffscreenCanvas(options.width ?? 1, options.height ?? 1);
    png.getContext("2d")?.fillRect(0, 0, 9, 9);
    return {
      result: png.convertToBlob().then((blob) => ({
        blob,
        image: null,
        width: options.width,
        height: options.height,
        samples: options.samples,
        elapsedMs: 1,
        camera: options.camera ?? "",
        view: options.camera ? null : [1, 2, 3],
        grade: "",
        light: new ArrayBuffer(8),
      })),
      progress: { state: "done", fraction: 1, prepared: { done: 0, total: 0 } },
      device: null,
      onDevice: () => () => undefined,
      onProgress: () => () => undefined,
      onPreview: () => () => undefined,
    };
  },
  canChooseFolder: () => false,
  Darkroom: class {
    open = () => 7;
    forget = () => undefined;
    small = () => new Promise(() => undefined);
    file = async (_: number, __: string, options: FileOptions) => {
      seen.files.push(options);
      return new Blob(["written"], { type: `image/${options.format.replace("16", "")}` });
    };
  },
}));

const saved: string[] = [];
let forgotten = 0;
const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
  this: HTMLAnchorElement,
) {
  saved.push(this.download);
});

beforeEach(async () => {
  for (const list of [seen.made, seen.files, saved]) list.length = 0;
  resetStorage();
  localStorage.removeItem("bidcad:render");
  const kept = browserHistory();
  await kept.remove((await kept.all()).map((p) => p.id));
});
afterEach(async () => {
  click.mockClear();
  // Nothing is written down any more when the next test begins.
  await waitFor(async () =>
    expect((await browserHistory().all()).length + forgotten).toBeGreaterThanOrEqual(seen.made.length),
  );
  forgotten = 0;
});

async function open() {
  const engine = threeEngine();
  await renderWithEngine(engine);
  show3dView(engine);
  const panel = await openFromToolbar("Render a picture");
  await within(panel).findByRole("button", { name: "Render picture" });
  return panel;
}
const button = (panel: HTMLElement, name: string) => within(panel).getByRole("button", { name });
async function choose(panel: HTMLElement, name: string, option: string) {
  await userEvent.click(await within(panel).findByRole("combobox", { name }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}
async function type(panel: HTMLElement, name: string, text: string) {
  const field = within(panel).getByRole("textbox", { name });
  await userEvent.clear(field);
  await userEvent.type(field, text);
}

describe("files of the pictures", () => {
  it("are as large on paper as was asked", async () => {
    const panel = await open();
    await userEvent.click(within(panel).getByRole("radio", { name: "Custom, your size" }));
    await choose(panel, "Measured in", "Centimetres");
    await type(panel, "Dots per inch", "100");
    await type(panel, "Width (cm)", "10.16");
    await type(panel, "Height (cm)", "5.08");
    // Finer, and as large.
    await type(panel, "Dots per inch", "50");
    await userEvent.click(button(panel, "Render picture"));
    expect(await within(panel).findByText("10.2 × 5.1 cm on paper, 50 dpi")).toBeTruthy();
    expect(seen.made[0]).toMatchObject({ width: 200, height: 100 });
    await waitFor(() => expect(seen.files.at(-1)).toMatchObject({ format: "png", dpi: 50 }));
  });

  it("can have 16 bits and no sky", async () => {
    const panel = await open();
    await userEvent.click(button(panel, "Render picture"));
    await choose(panel, "File type", "PNG, 16 bits for editing");
    await userEvent.click(within(panel).getByRole("checkbox", { name: "Transparent where the sky is" }));
    await waitFor(() => expect(seen.files.at(-1)).toMatchObject({ format: "png16", transparent: true }));
    await userEvent.click(await within(panel).findByRole("button", { name: "Download PNG 16" }));
    expect(saved).toEqual(["Current view.png"]);
    await choose(panel, "File type", "JPEG");
    expect(within(panel).queryByRole("checkbox", { name: "Transparent where the sky is" })).toBeNull();
    await waitFor(() => expect(seen.files.at(-1)).toMatchObject({ format: "jpeg", transparent: false }));
  });

  it("are saved together with names made by a pattern", async () => {
    const panel = await open();
    await userEvent.click(within(panel).getByRole("checkbox", { name: "Living room" }));
    await userEvent.click(button(panel, "Render 2 pictures"));
    await userEvent.click(await within(panel).findByRole("button", { name: "Names of the files" }));
    await userEvent.click(button(panel, "Number"));
    await within(panel).findByText("For example: Living room 2.png");
    await userEvent.click(button(panel, "Download all 2"));
    await within(panel).findByText("Saved 2 pictures.");
    expect(saved).toHaveLength(1);
    expect(saved[0]).toMatch(/\.zip$/);
  });

  it("are made again from the same place, also after a reload", async () => {
    const panel = await open();
    await userEvent.click(button(panel, "Render picture"));
    await userEvent.click(await within(panel).findByRole("button", { name: "Again" }));
    await waitFor(() => expect(seen.made).toHaveLength(2));
    expect(seen.made[1]).toMatchObject({ width: 640, height: 360, samples: 16, view: [1, 2, 3] });
    const past = await within(panel).findByRole("button", { name: "Last pictures (2)" });
    await userEvent.click(past);
    const list = within(panel).getByRole("list", { name: "Last pictures" });
    const [first] = within(list).getAllByRole("button", { name: "Again" });
    act(() => first?.click());
    await waitFor(() => expect(seen.made).toHaveLength(3));
    expect(seen.made[2]).toMatchObject({ width: 640, view: [1, 2, 3] });
    await waitFor(async () => expect(await browserHistory().all()).toHaveLength(3));
    for (const p of await browserHistory().all()) expect(p.thumb?.size ?? 1e9).toBeLessThan(20_000);
    await userEvent.click(
      within(list).getAllByRole("button", { name: /^Forget this picture/ })[0] as HTMLElement,
    );
    forgotten = 1;
    await waitFor(async () => expect(await browserHistory().all()).toHaveLength(2));
  });
});

describe("the last pictures", () => {
  const past = (i: number, drawing: string): PastPicture => ({
    id: `${drawing}${i}`,
    drawing,
    at: i,
    label: "a",
    camera: "",
    width: 1,
    height: 1,
    samples: 1,
    denoise: true,
    hidden: true,
    dpi: null,
    view: null,
    grade: "",
    thumb: null,
  });

  it("never grow beyond a limit", () => {
    const many = Array.from({ length: PER_DRAWING + 2 }, (_, i) => past(i, "a"));
    expect(surplus(many).sort()).toEqual(["a0", "a1"]);
    const drawings = Array.from({ length: IN_ALL + 3 }, (_, i) => past(i, `d${i}-`));
    expect(surplus(drawings)).toHaveLength(3);
  });

  it("leave out what another version or something else wrote", () => {
    expect(pastPicture(past(1, "a"))).toEqual(past(1, "a"));
    for (const bad of [
      null,
      3,
      {},
      { ...past(1, "a"), at: "now" },
      { ...past(1, "a"), grade: "x".repeat(1e5) },
    ])
      expect(pastPicture(bad)).toBeNull();
    expect(pastPicture({ ...past(1, "a"), view: ["x"], thumb: "no" })).toMatchObject({
      view: null,
      thumb: null,
    });
  });
});
