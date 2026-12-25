import { type Container, chooseEncoding, type VideoQuality } from "@bidcad/engine-client";

/** The file this browser makes of a video. `container` is `null` when it cannot make the kind that was chosen. */
export interface VideoFormat {
  container: Container | null;
  /** "MP4 (H.264)": names of formats are the same in every language. */
  name: string;
  /** Bits a second, about. */
  bitrate: number;
}

const CODECS: Readonly<Record<string, string>> = { avc1: "H.264", vp09: "VP9", av01: "AV1" };

const known = new Map<string, Promise<VideoFormat>>();

/** Asked once for each size: the browser tries its encoder. */
export function videoFormat(
  v: {
    width: number;
    height: number;
    fps: number;
    quality: VideoQuality;
  },
  container: Container,
): Promise<VideoFormat> {
  const key = `${container} ${v.width} ${v.height} ${v.fps} ${v.quality}`;
  let answer = known.get(key);
  if (answer === undefined) {
    answer = chooseEncoding(v, container).then(
      (e) =>
        e === null
          ? { container: null, name: "", bitrate: 0 }
          : {
              container: e.container,
              name: `${e.container === "mp4" ? "MP4" : "WebM"} (${CODECS[e.config.codec.slice(0, 4)] ?? e.config.codec})`,
              bitrate: e.config.bitrate ?? 0,
            },
      () => ({ container: null, name: "", bitrate: 0 }),
    );
    known.set(key, answer);
  }
  return answer;
}
