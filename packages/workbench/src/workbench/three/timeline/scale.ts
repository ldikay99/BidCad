/* Time on the screen: the ruler, zooming, snapping, and how a moment is written and typed. */

/** Room before the first second and after the last, CSS pixels. */
export const PAD = 12;
/** CSS pixels a second takes, at the most and at the least. */
export const ZOOM = { min: 0.5, max: 1200 } as const;

export function clampZoom(perSecond: number): number {
  return Math.min(ZOOM.max, Math.max(ZOOM.min, perSecond));
}

export const xOf = (time: number, perSecond: number): number => PAD + time * perSecond;
export const timeOf = (x: number, perSecond: number): number => Math.max(0, (x - PAD) / perSecond);

/** The zoom that shows `seconds` in `width`, with some room to go on after the end. */
export function fitZoom(seconds: number, width: number): number {
  const shown = Math.max(4, seconds * 1.12);
  return clampZoom((Math.max(width, 80) - 2 * PAD) / shown);
}

/** The nearest image. */
export function toFrame(time: number, fps: number): number {
  return Math.max(0, Math.round(time * fps) / fps);
}

export interface Tick {
  time: number;
  /** Written beside it; `null` for the small ones. */
  label: string | null;
}

const STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600] as const;
/** The least a written tick and a small one take, CSS pixels. */
const WRITTEN = 62;
const SMALL = 7;

/** Images of a written tick below a second, for each rate. */
function frameSteps(fps: number): readonly number[] {
  if (fps === 24) return [1, 2, 4, 6, 12];
  return fps === 60 ? [1, 2, 5, 10, 15, 30] : [1, 2, 5, 10, 15];
}

/** The ticks between two moments. */
export function ticks(from: number, to: number, perSecond: number, fps: number): readonly Tick[] {
  const units = [...frameSteps(fps).map((n) => n / fps), ...STEPS];
  const big = units.find((u) => u * perSecond >= WRITTEN) ?? 3600;
  const small = units.find((u) => u * perSecond >= SMALL && isWhole(big / u)) ?? big;
  const out: Tick[] = [];
  const last = Math.min(Math.ceil(to / small), Math.floor(from / small) + 2000);
  for (let i = Math.max(0, Math.floor(from / small)); i <= last; i++) {
    const time = i * small;
    out.push({ time, label: isWhole(time / big) ? clock(time, fps, big < 1) : null });
  }
  return out;
}

const isWhole = (v: number) => Math.abs(v - Math.round(v)) < 1e-6;

/** "0:05:12": minutes, seconds and images; without the images where they are always none. */
export function clock(seconds: number, fps: number, frames = true): string {
  const all = Math.max(0, Math.round(seconds * fps));
  const whole = Math.floor(all / fps);
  const two = (n: number) => String(n).padStart(2, "0");
  const base = `${Math.floor(whole / 60)}:${two(whole % 60)}`;
  return frames ? `${base}:${two(all % fps)}` : base;
}

/** A moment typed by a person: "5", "5.5" or "5,5" seconds, "1:05", "0:05:12" with images. */
export function readClock(text: string, fps: number): number | null {
  const parts = text.trim().replace(",", ".").split(":");
  if (parts.length > 3 || parts.some((p) => !/^\d+(\.\d*)?$|^\.\d+$/.test(p.trim()))) return null;
  const n = parts.map(Number);
  const [a = 0, b = 0, c = 0] = n;
  if (n.length === 1) return a;
  return a * 60 + b + (n.length === 3 ? c / fps : 0);
}

/** How near a drag jumps onto something, CSS pixels. */
export const SNAP_PX = 8;

/**
 * Where a moment that is dragged ends: on a near key, the playhead or a whole second, else on an image.
 * `on` is what it jumped to, to be shown.
 */
export function snap(
  time: number,
  { marks, perSecond, fps, off }: { marks: readonly number[]; perSecond: number; fps: number; off: boolean },
): { time: number; on: number | null } {
  const free = toFrame(time, fps);
  if (off) return { time: free, on: null };
  const reach = SNAP_PX / perSecond;
  let on: number | null = null;
  for (const m of marks) if (Math.abs(m - time) <= reach && nearer(m, on, time)) on = m;
  // Keys and the playhead win over the ruler.
  const second = Math.round(time);
  if (on === null && perSecond >= 3 * SNAP_PX && Math.abs(second - time) <= reach) on = second;
  return on === null ? { time: free, on } : { time: Math.max(0, on), on };
}

const nearer = (m: number, than: number | null, time: number) =>
  than === null || Math.abs(m - time) < Math.abs(than - time);
