// How long a video takes, told by a few of its images: with a pretended engine and a pretended worker whose
// clock runs as the test says, so nothing waits.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FILM_NUMBERS, type VideoReply, type VideoRequest } from "../src/video/messages.ts";
import { isEnough, paceOf, RUN, WARM } from "../src/video/pace.ts";
import { fewOf, measureVideo } from "../src/video/video.ts";

/** When each image began, for images that take `each(i)`; the last number: when all of them were done. */
const begun = (images: number, each: (i: number) => number, start = 0) => {
  const out = [start];
  for (let i = 0; i < images; i++) out.push((out[i] ?? 0) + each(i));
  return out;
};
/** The first image of each run waits for the card, that of the video longest, and the ones behind it for that one. */
const slowFirst = (usual: number) => (i: number) => {
  const [first, behind] = i < RUN ? [5000, 900] : [400, 100];
  return i % RUN === 0 ? first : i % RUN < WARM ? behind : usual;
};

describe("the pace of a video", () => {
  it("is that of the later images of each run, with the start once", () => {
    const pace = paceOf(begun(RUN * 2, slowFirst(40), 1000));
    expect(pace?.frameMs).toBe(40);
    // All that the first run takes more than its images when the card is ready.
    expect(pace?.startMs).toBe(1000 + 5000 + 900 * (WARM - 1) - 40 * WARM);
  });

  it("is not known while only images were made that waited for the card", () => {
    for (let images = 0; images < WARM + 5; images++) {
      expect(paceOf(begun(images, slowFirst(40)))).toBeNull();
      expect(isEnough(begun(images, slowFirst(40)))).toBe(false);
    }
  });

  it("does not follow one image that something else held up", () => {
    const each = (i: number) => (i === RUN - 2 ? 2000 : slowFirst(40)(i));
    expect(paceOf(begun(RUN, each))?.frameMs).toBe(40);
  });

  it("is known well enough when two places of the video take the same", () => {
    expect(isEnough(begun(RUN, slowFirst(40)))).toBe(false);
    expect(isEnough(begun(RUN * 2, slowFirst(40)))).toBe(true);
    const outside = (i: number) => slowFirst(i < RUN ? 40 : 80)(i);
    expect(isEnough(begun(RUN * 2, outside))).toBe(false);
  });

  it("does not make anybody wait for a better number where every image is slow", () => {
    const slow = slowFirst(700);
    const images = Array.from({ length: RUN * 2 }, (_, i) => i).find((n) => isEnough(begun(n, slow)));
    expect(images).toBeLessThan(RUN);
    expect(paceOf(begun(images ?? 0, slow))?.frameMs).toBe(700);
  });
});

describe("measuring a video", () => {
  let each: (i: number) => number;
  let made = 0;

  class PretendedWorker {
    onmessage: ((e: { data: VideoReply }) => void) | null = null;
    onerror: unknown = null;
    #enough = false;
    #post(m: VideoReply): void {
      this.onmessage?.({ data: m });
    }
    postMessage(m: VideoRequest): void {
      if (m.type === "open") void this.#make(m.frames);
      if (m.type === "control" && m.what === "finish") this.#enough = true;
    }
    async #make(frames: number): Promise<void> {
      await Promise.resolve();
      this.#post({ type: "open", drawn: "A card" });
      let at = performance.timeOrigin + performance.now();
      made = 0;
      while (made < frames && !this.#enough) {
        this.#post({ type: "begun", at });
        at += each(made++);
        await new Promise((resolve) => setTimeout(resolve, 0));
      }
      this.#post({ type: "begun", at });
      const spent = { ready: 0, draw: 0, take: 0, wait: 0, all: 0 };
      this.#post({ type: "done", blob: null, bytes: 1, frames: made, spent });
    }
    terminate(): void {}
  }
  class PretendedEncoder {
    static isConfigSupported = async () => ({ supported: true });
    state = "configured";
    readonly #output: () => void;
    constructor(o: { output: () => void }) {
      this.#output = o.output;
    }
    configure(): void {}
    encode(): void {
      this.#output();
    }
    async flush(): Promise<void> {}
    close(): void {
      this.state = "closed";
    }
  }
  const engine = (frames: number) => ({
    ext: (async (method: string) => {
      if (method === "view3d.film")
        return {
          value: { name: "Tour", seconds: frames / 30, frames, layers: [], tracks: "" },
          bytes: new Float64Array(frames * FILM_NUMBERS).buffer,
        };
      return { value: { view: {} }, bytes: new ArrayBuffer(8) };
    }) as never,
  });
  const options = { tour: "1", width: 1280, height: 720 };

  beforeEach(() => {
    vi.stubGlobal("Worker", PretendedWorker);
    vi.stubGlobal("VideoEncoder", PretendedEncoder);
    vi.stubGlobal(
      "VideoFrame",
      class {
        close(): void {}
      },
    );
  });
  afterEach(() => vi.unstubAllGlobals());

  it("counts the images that waited for the card only once", async () => {
    each = slowFirst(40);
    const cost = await measureVideo(engine(450), options);
    expect(cost).toMatchObject({ frames: 450, seconds: 15, device: "A card" });
    expect(cost.frameMs).toBeCloseTo(40, 3);
    const start = 5000 + 900 * (WARM - 1) - 40 * WARM;
    expect(cost.totalMs).toBeGreaterThan(start + 450 * 40 - 1);
    expect(cost.totalMs).toBeLessThan(start + 450 * 40 + 500);
  });

  it("stops as soon as the number is steady, and looks at one place more when it is not", async () => {
    each = slowFirst(40);
    await measureVideo(engine(450), options);
    expect(made).toBeLessThan(RUN * 2 + 3);
    each = (i) => slowFirst(i < RUN ? 40 : 80)(i);
    const cost = await measureVideo(engine(450), options);
    expect(made).toBeLessThan(RUN * 3 + 3);
    expect(cost.frameMs).toBeCloseTo((40 + 80 + 80) / 3, 3);
  });

  it("makes all of a video that is no longer than what would be measured", async () => {
    each = slowFirst(40);
    const cost = await measureVideo(engine(8), options);
    expect(made).toBe(8);
    // It was made: that is its time, the pretended clock aside.
    expect(cost).toMatchObject({ frames: 8, startMs: 0 });
    expect(cost.totalMs).toBeGreaterThan(0);
    expect(cost.totalMs).toBeLessThan(5000);
  });

  it("asks for enough images of one place to have some that did not wait", () => {
    const few = fewOf(new Float64Array(450 * FILM_NUMBERS), 450);
    expect(few.length / FILM_NUMBERS).toBe(RUN * 4);
    expect(RUN - WARM).toBeGreaterThanOrEqual(4);
  });
});
