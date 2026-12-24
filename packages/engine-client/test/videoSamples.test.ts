// How many samples the images of a realistic video get, on the card and on the processor.
import { afterEach, describe, expect, it, vi } from "vitest";
import { timesOf } from "../src/card/alone.ts";
import type { CardReply, CardRequest } from "../src/card/messages.ts";
import { type RenderSource, render3d } from "../src/render3d.ts";
import { FILM_NUMBERS } from "../src/video/messages.ts";
import { firstOnes, measureVideo, prepare, Tracer, type VideoOptions } from "../src/video/video.ts";

vi.mock("../src/render3d.ts", async (original) => ({
  ...(await original<typeof import("../src/render3d.ts")>()),
  render3d: vi.fn(),
}));
afterEach(() => {
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

const image = () => ({ close: () => undefined }) as unknown as ImageBitmap & VideoFrame;

/** The numbers of an image that tell the height of the sun, that a take begins and that a door moved. */
const [SUN, CUT, OPENS] = [11, 13, 14];

/** Images of a camera that goes forward; `set`: [image, number, value]. */
function posesOf(frames: number, set: [number, number, number][] = []): Float64Array<ArrayBuffer> {
  const poses = new Float64Array(frames * FILM_NUMBERS);
  for (let i = 0; i < frames; i++) poses[i * FILM_NUMBERS + 1] = i / 2;
  for (const [i, at, value] of set) poses[i * FILM_NUMBERS + at] = value;
  return poses;
}
function engine(poses = posesOf(2)): RenderSource {
  const frames = poses.length / FILM_NUMBERS;
  const ext = async (method: string) =>
    method === "view3d.film"
      ? { value: { frames, seconds: frames / 30, images: frames }, bytes: poses.buffer }
      : { value: { samples: 64, grade: "" }, bytes: new ArrayBuffer(8) };
  return { ext } as unknown as RenderSource;
}
const options = (o: Partial<VideoOptions>): VideoOptions => ({
  tour: "A1",
  width: 32,
  height: 16,
  picture: "realistic",
  samples: 2,
  ...o,
});

/** A card that takes `ms` for each time it makes an image: several for the first one of a take or a scene, as `Studio`. */
function card(ms = 0) {
  const asked: CardRequest[] = [];
  const made: { image: number; times: number }[] = [];
  let help = false;
  let now = 0;
  vi.spyOn(performance, "now").mockImplementation(() => now);
  const worker = {
    onmessage: null as ((e: { data: CardReply }) => void) | null,
    postMessage(m: CardRequest) {
      asked.push(m);
      if (m.type === "open" || m.type === "cut") help = false;
      if (m.type === "frame") {
        const times = help ? 1 : timesOf(m.spec.samples);
        now += ms * times;
        help = true;
        made.push({ image: (m.spec.seed ?? 0) - 1, times });
      }
      const answer: CardReply | null =
        m.type === "open"
          ? { type: "open", card: "maker model" }
          : m.type === "frame"
            ? { type: "frame", id: m.id, frame: image() }
            : null;
      if (answer) queueMicrotask(() => worker.onmessage?.({ data: answer }));
    },
    terminate() {},
  };
  return { asked, made, options: { createWorker: () => worker as unknown as Worker } };
}

it("are few on the card, where images help each other", async () => {
  const { asked, options: on } = card();
  await measureVideo(engine(), options({ card: on }));
  const frames = asked.flatMap((m) => (m.type === "frame" ? [m.spec] : []));
  expect(frames.length).toBeGreaterThan(0);
  for (const f of frames) expect(f).toMatchObject({ samples: 2, swift: true });
});

describe("the time told for a realistic video", () => {
  const FILMS: Record<string, [number, number, number][]> = {
    "one take": [[0, CUT, 1]],
    "takes with cuts between them": [0, 6, 7, 15].map((i) => [i, CUT, 1]),
    "a cut where it is measured": [0, 10, 11, 12].map((i) => [i, CUT, 1]),
    "a door that moves": [0, 1, 2, 3].map((k) => [8 + k, OPENS, 1]),
    "a sun that moves slowly": Array.from({ length: 20 }, (_, i) => [i, SUN, i * 0.0025]),
    "a sun that moves in every image": Array.from({ length: 20 }, (_, i) => [i, SUN, i * 0.05]),
  };
  it.each(Object.entries(FILMS))("is what all its images take: %s", async (_, set) => {
    const poses = posesOf(20, set);
    const cost = await measureVideo(engine(poses), options({ card: card(100).options }));
    // The whole of it, image after image, on the same card.
    const film = card(100);
    const [source, wanted] = [engine(poses), options({ card: film.options })];
    const tracer = new Tracer(source, wanted, await prepare(source, wanted));
    await tracer.open();
    for (let i = 0; i < 20; i++) (await tracer.image(i)).close();
    tracer.close();
    expect(film.made.map((m) => m.image)).toEqual(Array.from({ length: 20 }, (_, i) => i));
    expect(film.made.map((m) => m.times > 1)).toEqual(firstOnes(poses, 20));
    expect(cost.totalMs).toBe(100 * film.made.reduce((sum, m) => sum + m.times, 0));
  });

  it("has nothing on top where every image has the samples it needs", async () => {
    const poses = posesOf(20, FILMS["takes with cuts between them"]);
    const on = card(100).options;
    expect(await measureVideo(engine(poses), options({ card: on, samples: 64 }))).toMatchObject({
      frameMs: 100,
      startMs: 0,
      totalMs: 2000,
    });
  });
});

it("are never so few on the processor, where every image is on its own", async () => {
  const job = { result: Promise.resolve({ image: image(), blob: new Blob() }), cancel() {} };
  vi.mocked(render3d).mockReturnValue(job as unknown as ReturnType<typeof render3d>);
  await measureVideo(engine(), options({ device: "processor" }));
  expect(vi.mocked(render3d).mock.calls[0]?.[1]).toMatchObject({ samples: 16 });
  await measureVideo(engine(), options({ device: "processor", samples: 40 }));
  expect(vi.mocked(render3d).mock.calls.at(-1)?.[1]).toMatchObject({ samples: 40 });
});
