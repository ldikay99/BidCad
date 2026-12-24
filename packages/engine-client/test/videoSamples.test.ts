// How many samples the images of a realistic video get, on the card and on the processor.
import { afterEach, expect, it, vi } from "vitest";
import type { CardReply, CardRequest } from "../src/card/messages.ts";
import { type RenderSource, render3d } from "../src/render3d.ts";
import { FILM_NUMBERS } from "../src/video/messages.ts";
import { measureVideo, type VideoOptions } from "../src/video/video.ts";

vi.mock("../src/render3d.ts", async (original) => ({
  ...(await original<typeof import("../src/render3d.ts")>()),
  render3d: vi.fn(),
}));
afterEach(() => vi.clearAllMocks());

const image = () => ({ close: () => undefined }) as unknown as ImageBitmap & VideoFrame;

/** Two images of a camera that goes forward. */
function engine(): RenderSource {
  const poses = new Float64Array(2 * FILM_NUMBERS);
  poses[FILM_NUMBERS + 1] = 0.5;
  const ext = async (method: string) =>
    method === "view3d.film"
      ? { value: { frames: 2, seconds: 1, images: 2 }, bytes: poses.buffer }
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

it("are few on the card, where images help each other", async () => {
  const asked: CardRequest[] = [];
  const worker = {
    onmessage: null as ((e: { data: CardReply }) => void) | null,
    postMessage(m: CardRequest) {
      asked.push(m);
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
  await measureVideo(engine(), options({ card: { createWorker: () => worker as unknown as Worker } }));
  const frames = asked.flatMap((m) => (m.type === "frame" ? [m.spec] : []));
  expect(frames.length).toBeGreaterThan(0);
  for (const f of frames) expect(f).toMatchObject({ samples: 2, swift: true });
});

it("are never so few on the processor, where every image is on its own", async () => {
  const job = { result: Promise.resolve({ image: image(), blob: new Blob() }), cancel() {} };
  vi.mocked(render3d).mockReturnValue(job as unknown as ReturnType<typeof render3d>);
  await measureVideo(engine(), options({ device: "processor" }));
  expect(vi.mocked(render3d).mock.calls[0]?.[1]).toMatchObject({ samples: 16 });
  await measureVideo(engine(), options({ device: "processor", samples: 40 }));
  expect(vi.mocked(render3d).mock.calls.at(-1)?.[1]).toMatchObject({ samples: 40 });
});
