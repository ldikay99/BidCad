// What both containers need to know about a video, and the images they are given.
import type { Sink } from "./sink.ts";

export interface Track {
  width: number;
  height: number;
  /** Images a second: every image is shown for the same time. */
  fps: number;
  /** As WebCodecs names it: `avc1.640028`, `vp09.00.40.08`, `av01.0.08M.08`. */
  codec: string;
}

/** An encoded image. */
export interface Packet {
  data: Uint8Array;
  /** Which image of the video it is, from 0. */
  index: number;
  key: boolean;
}

export interface Muxer {
  readonly mime: string;
  /** Images arrive in the order they are decoded. */
  add(p: Packet, about: Description | null): Promise<void>;
  /** Write what comes after the images. The video in memory, if it is there. */
  finish(): Promise<Blob | null>;
}

export type MuxerFor = (sink: Sink, track: Track) => Muxer;

/** Seconds since 1904, as MP4 counts them, never past what four bytes hold. */
export function macTime(ms: number): number {
  return Math.min(0xffff_ffff, Math.max(0, Math.floor(ms / 1000) + 2_082_844_800));
}

/** What an encoder says about its video with the first image. */
export interface Description {
  /** What decoders need before the first image (`avcC`, `av1C`), if anything. */
  bytes: Uint8Array | null;
  color: Color;
}

/** Numbers of ITU-T H.273. */
export interface Color {
  primaries: number;
  transfer: number;
  matrix: number;
  full: boolean;
}

const PRIMARIES: Readonly<Record<string, number>> = {
  bt709: 1,
  bt470bg: 5,
  smpte170m: 6,
  bt2020: 9,
  smpte432: 12,
};
const TRANSFER: Readonly<Record<string, number>> = { bt709: 1, smpte170m: 6, linear: 8, "iec61966-2-1": 13 };
const MATRIX: Readonly<Record<string, number>> = {
  rgb: 0,
  bt709: 1,
  bt470bg: 5,
  smpte170m: 6,
  "bt2020-ncl": 9,
};

/** The colours of an encoder's `colorSpace`; what it leaves out is BT.709, as players take it. */
export function colorOf(c: VideoColorSpaceInit | undefined | null): Color {
  return {
    primaries: PRIMARIES[c?.primaries ?? ""] ?? 1,
    transfer: TRANSFER[c?.transfer ?? ""] ?? 1,
    matrix: MATRIX[c?.matrix ?? ""] ?? 1,
    full: c?.fullRange === true,
  };
}
