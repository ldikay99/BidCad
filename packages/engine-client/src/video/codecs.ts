// Which codec and container: what this browser says it encodes, on the graphics card if it can.
//
// A page cannot choose between two cards; `prefer-hardware` leaves it to the browser, which uses the card
// the system gives it. That is asked for first, then any encoder the browser has.
import type { Track } from "./muxer.ts";

export type Container = "mp4" | "webm";
export type VideoQuality = "small" | "good" | "best";

export interface Encoding {
  container: Container;
  config: VideoEncoderConfig;
  /** What the browser was asked for: not a promise that the card does it. */
  hardware: boolean;
}

export interface VideoShape extends Omit<Track, "codec"> {
  quality: VideoQuality;
}

/** The part of WebCodecs asked. */
export interface EncoderSupport {
  isConfigSupported(c: VideoEncoderConfig): Promise<{ supported?: boolean }>;
}

/** Bits for each pixel of each image, about: rooms with fine patterns need more than films. */
const BITS: Readonly<Record<VideoQuality, number>> = { small: 0.06, good: 0.13, best: 0.26 };
/** What the newer codecs need for the same look. */
const SHARE = { avc1: 1, vp09: 0.75, av01: 0.6 } as const;

/** Codecs count colours for blocks of two by two pixels: an odd side loses one. */
export function evenSize(size: { width: number; height: number }): { width: number; height: number } {
  const even = (v: number) => Math.max(2, Math.floor(v / 2) * 2);
  return { width: even(size.width), height: even(size.height) };
}

export function bitrate({ width, height, fps, quality }: VideoShape, share = 1): number {
  // Twice as many images a second are not twice as much to say.
  const rate = 30 * (fps / 30) ** 0.6;
  return Math.round(Math.min(240e6, Math.max(400e3, width * height * rate * BITS[quality] * share)));
}

/** H.264 levels: name, macroblocks an image and a second. */
const AVC: readonly (readonly [string, number, number])[] = [
  ["1e", 1620, 40_500],
  ["1f", 3600, 108_000],
  ["20", 5120, 216_000],
  ["28", 8192, 245_760],
  ["2a", 8704, 522_240],
  ["32", 22_080, 589_824],
  ["33", 36_864, 983_040],
  ["34", 36_864, 2_073_600],
  ["3c", 139_264, 4_177_920],
  ["3d", 139_264, 8_355_840],
  ["3e", 139_264, 16_711_680],
];
/** VP9 levels: name, pixels an image and a second. */
const VP9: readonly (readonly [string, number, number])[] = [
  ["30", 552_960, 20_736_000],
  ["31", 983_040, 36_864_000],
  ["40", 2_228_224, 83_558_400],
  ["41", 2_228_224, 160_432_128],
  ["50", 8_912_896, 311_951_360],
  ["51", 8_912_896, 588_251_136],
  ["52", 8_912_896, 1_176_502_272],
  ["60", 35_651_584, 1_176_502_272],
  ["61", 35_651_584, 2_353_004_544],
  ["62", 35_651_584, 4_706_009_088],
];
/** AV1 levels: number, pixels an image and a second. */
const AV1: readonly (readonly [string, number, number])[] = [
  ["04", 665_856, 24_969_600],
  ["05", 1_065_024, 39_938_400],
  ["08", 2_359_296, 77_856_768],
  ["09", 2_359_296, 155_713_536],
  ["12", 8_912_896, 273_705_600],
  ["13", 8_912_896, 547_430_400],
  ["14", 8_912_896, 1_094_860_800],
  ["16", 35_651_584, 1_176_502_272],
  ["17", 35_651_584, 2_189_721_600],
  ["18", 35_651_584, 4_379_443_200],
];

function level(
  table: readonly (readonly [string, number, number])[],
  size: number,
  fps: number,
): string | null {
  return table.find(([, most, rate]) => size <= most && size * fps <= rate)?.[0] ?? null;
}

/** The codecs worth asking for, the best one first. */
export function candidates(v: VideoShape): { container: Container; codec: string }[] {
  const { width, height, fps } = v;
  const pixels = width * height;
  const avc = level(AVC, Math.ceil(width / 16) * Math.ceil(height / 16), fps);
  const vp9 = level(VP9, pixels, fps);
  const av1 = level(AV1, pixels, fps);
  const out: { container: Container; codec: string }[] = [];
  // High, main and baseline profiles.
  if (avc)
    for (const profile of ["6400", "4d00", "42e0"])
      out.push({ container: "mp4", codec: `avc1.${profile}${avc}` });
  if (vp9) out.push({ container: "webm", codec: `vp09.00.${vp9}.08` });
  if (av1) out.push({ container: "webm", codec: `av01.0.${av1}M.08` });
  return out;
}

/**
 * How to encode a video here: the first codec of `candidates` the graphics card takes, else the first one the
 * browser takes. `only` limits it to a container. `null`: this browser cannot.
 */
export async function chooseEncoding(
  v: VideoShape,
  only?: Container,
  support: EncoderSupport | undefined = (globalThis as { VideoEncoder?: EncoderSupport }).VideoEncoder,
  works: (c: VideoEncoderConfig) => Promise<boolean> = tryEncoding,
): Promise<Encoding | null> {
  if (!support) return null;
  const list = candidates(v).filter((c) => only === undefined || c.container === only);
  const containers = [...new Set(list.map((c) => c.container))];
  for (const container of containers) {
    for (const hardware of [true, false]) {
      for (const { codec } of list.filter((c) => c.container === container)) {
        const kind = codec.slice(0, 4) as keyof typeof SHARE;
        const config: VideoEncoderConfig = {
          codec,
          width: v.width,
          height: v.height,
          framerate: v.fps,
          bitrate: bitrate(v, SHARE[kind]),
          bitrateMode: "variable",
          latencyMode: "quality",
          hardwareAcceleration: hardware ? "prefer-hardware" : "no-preference",
          ...(container === "mp4" ? { avc: { format: "avc" as const } } : {}),
        };
        try {
          if ((await support.isConfigSupported(config)).supported === true && (await works(config)))
            return { container, config, hardware };
        } catch {
          // A browser that does not know the codec at all.
        }
      }
    }
  }
  return null;
}

/** Encode two empty images: some encoders are there and yet do not start. */
export async function tryEncoding(config: VideoEncoderConfig): Promise<boolean> {
  let images = 0;
  let failed = false;
  const encoder = new VideoEncoder({
    output: () => {
      images += 1;
    },
    error: () => {
      failed = true;
    },
  });
  try {
    encoder.configure(config);
    const { width, height } = config;
    const format = { format: "RGBX" as const, codedWidth: width, codedHeight: height };
    const empty = new Uint8Array(width * height * 4);
    for (const i of [0, 1]) {
      const frame = new VideoFrame(empty, { ...format, timestamp: i * 40_000, duration: 40_000 });
      encoder.encode(frame, { keyFrame: i === 0 });
      frame.close();
    }
    await encoder.flush();
  } catch {
    failed = true;
  }
  if (encoder.state !== "closed") encoder.close();
  return !failed && images === 2;
}
