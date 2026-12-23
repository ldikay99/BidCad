/*
 * Small pictures of materials: a lit sphere for plain finishes, a flat tile showing the pattern for the
 * patterned ones. Drawn on a canvas from the material's own fields and kept, so each is drawn once.
 */

import type { JsonValue } from "@bidcad/engine-client";

export type Rgb = readonly [number, number, number];

export interface Material {
  name: string;
  color: Rgb;
  color2: Rgb;
  roughness: number;
  metallic: number;
  opacity: number;
  transmission: number;
  emissionStrength: number;
  pattern: string;
  patternSize: readonly [number, number];
  /** Part of this drawing (not only of the library). */
  inDrawing: boolean;
  /** All its fields, as the engine lists them. */
  raw: Readonly<Record<string, JsonValue>>;
}

/** It has layers: its look is made by the tracer. */
export const isLiving = (m: Material): boolean => Array.isArray(m.raw.layers) && m.raw.layers.length > 0;

export type MaterialKind =
  | "living"
  | "wood"
  | "tiles"
  | "brick"
  | "stone"
  | "plaster"
  | "fabric"
  | "plants"
  | "water"
  | "metal"
  | "glass"
  | "light"
  | "plain";

/** What a person would call the material, from how it looks. */
export function kindOf(m: Material): MaterialKind {
  if (isLiving(m)) return "living";
  switch (m.pattern) {
    case "woodPlanks":
    case "woodGrain":
      return "wood";
    case "tiles":
      return "tiles";
    case "bricks":
      return "brick";
    case "marble":
    case "concrete":
    case "gravel":
      return "stone";
    case "plaster":
      return "plaster";
    case "fabric":
      return "fabric";
    case "grass":
      return "plants";
    case "water":
      return "water";
    case "brushed":
      return "metal";
  }
  if (m.emissionStrength > 0) return "light";
  if (m.transmission > 0.4 || m.opacity < 0.6) return "glass";
  return m.metallic > 0.5 ? "metal" : "plain";
}

export const SWATCH_PIXELS = 56;

const byte = (v: number) => Math.round(Math.max(0, Math.min(1, v)) * 255);
export const cssColor = (c: Rgb) => `rgb(${byte(c[0])}, ${byte(c[1])}, ${byte(c[2])})`;
export const hexColor = (c: Rgb) => `#${c.map((v) => byte(v).toString(16).padStart(2, "0")).join("")}`;

const mix = (a: Rgb, b: Rgb, t: number): Rgb => [
  a[0] + (b[0] - a[0]) * t,
  a[1] + (b[1] - a[1]) * t,
  a[2] + (b[2] - a[2]) * t,
];

/** The same numbers for the same name, so a swatch never changes between visits. */
function random(seed: number): () => number {
  let s = seed >>> 0 || 1;
  return () => {
    s ^= s << 13;
    s >>>= 0;
    s ^= s >>> 17;
    s ^= s << 5;
    s >>>= 0;
    return s / 4294967296;
  };
}

const seedOf = (text: string) => [...text].reduce((h, c) => (Math.imul(h, 31) + c.charCodeAt(0)) | 0, 7);

function sphere(ctx: CanvasRenderingContext2D, m: Material, size: number) {
  const image = ctx.createImageData(size, size);
  const light: Rgb = [-0.5, 0.6, 0.62];
  const shine = 4 + (1 - m.roughness) ** 3 * 90;
  const strength = 0.08 + (1 - m.roughness) * 0.6;
  const radius = size / 2 - 1;
  const alpha = m.transmission > 0.4 ? 0.55 : Math.max(0.25, m.opacity);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const nx = (x + 0.5 - size / 2) / radius;
      const ny = (size / 2 - y - 0.5) / radius;
      const r2 = nx * nx + ny * ny;
      if (r2 > 1) continue;
      const nz = Math.sqrt(1 - r2);
      const diffuse = Math.max(0, nx * light[0] + ny * light[1] + nz * light[2]);
      const h = Math.max(
        0,
        (nx * light[0] + ny * light[1] + nz * (light[2] + 1)) / Math.hypot(light[0], light[1], light[2] + 1),
      );
      const spec = h ** shine * strength;
      const lit = m.emissionStrength > 0 ? 1.1 : 0.28 + 0.8 * diffuse;
      const tint: Rgb = m.metallic > 0.5 ? m.color : [1, 1, 1];
      const i = (y * size + x) * 4;
      for (let k = 0; k < 3; k++) image.data[i + k] = byte((m.color[k] ?? 0) * lit + (tint[k] ?? 1) * spec);
      image.data[i + 3] = byte(alpha + spec);
    }
  }
  ctx.putImageData(image, 0, 0);
}

function pattern(ctx: CanvasRenderingContext2D, m: Material, size: number) {
  const rnd = random(seedOf(m.name + m.pattern));
  const fill = (c: Rgb, x = 0, y = 0, w = size, h = size) => {
    ctx.fillStyle = cssColor(c);
    ctx.fillRect(x, y, w, h);
  };
  const shade = () => mix(m.color, m.color2, rnd());
  const speckle = (count: number, dot: number) => {
    for (let i = 0; i < count; i++) fill(shade(), rnd() * size, rnd() * size, dot, dot);
  };
  const stroke = (c: Rgb, width: number, path: () => void) => {
    ctx.strokeStyle = cssColor(c);
    ctx.lineWidth = width;
    ctx.beginPath();
    path();
    ctx.stroke();
  };
  fill(m.color);
  switch (m.pattern) {
    case "woodPlanks":
      for (let row = 0; row < 4; row++) {
        const y = (row * size) / 4;
        const joint = rnd() * size;
        fill(shade(), 0, y, joint, size / 4);
        fill(shade(), joint, y, size - joint, size / 4);
        fill(mix(m.color, [0, 0, 0], 0.45), joint, y, 1, size / 4);
        fill(mix(m.color, [0, 0, 0], 0.45), 0, y, size, 1);
      }
      break;
    case "woodGrain":
      for (let i = 0; i < 9; i++) {
        const y = rnd() * size;
        stroke(shade(), 1 + rnd() * 2, () => {
          ctx.moveTo(0, y);
          ctx.bezierCurveTo(size / 3, y + rnd() * 8 - 4, (2 * size) / 3, y + rnd() * 8 - 4, size, y);
        });
      }
      break;
    case "tiles":
      fill(m.color2);
      for (let i = 0; i < 4; i++)
        fill(
          m.color,
          (i % 2) * (size / 2) + 1,
          Math.floor(i / 2) * (size / 2) + 1,
          size / 2 - 2,
          size / 2 - 2,
        );
      break;
    case "bricks":
      fill(m.color2);
      for (let row = 0; row < 5; row++) {
        const y = (row * size) / 5;
        for (let col = -1; col < 3; col++) {
          const x = col * (size / 2) + (row % 2) * (size / 4);
          fill(mix(m.color, [0, 0, 0], rnd() * 0.2), x + 1, y + 1, size / 2 - 2, size / 5 - 2);
        }
      }
      break;
    case "marble":
      for (let i = 0; i < 6; i++) {
        let x = rnd() * size;
        let y = 0;
        stroke(mix(m.color, m.color2, 0.6 + rnd() * 0.4), 0.6 + rnd(), () => {
          ctx.moveTo(x, y);
          while (y < size) {
            x += rnd() * 14 - 7;
            y += 4 + rnd() * 8;
            ctx.lineTo(x, y);
          }
        });
      }
      break;
    case "concrete":
      speckle(260, 1.5);
      break;
    case "plaster":
      speckle(500, 1);
      break;
    case "fabric":
      for (let i = 0; i < size; i += 3) {
        fill(mix(m.color, m.color2, 0.5 + rnd() * 0.5), 0, i, size, 1);
        fill(mix(m.color, m.color2, rnd() * 0.5), i, 0, 1, size);
      }
      break;
    case "grass":
      for (let i = 0; i < 160; i++) {
        const [x, y] = [rnd() * size, rnd() * size];
        stroke(shade(), 1, () => {
          ctx.moveTo(x, y);
          ctx.lineTo(x + rnd() * 4 - 2, y - 3 - rnd() * 5);
        });
      }
      break;
    case "gravel":
      for (let i = 0; i < 90; i++) {
        ctx.fillStyle = cssColor(shade());
        ctx.beginPath();
        ctx.ellipse(rnd() * size, rnd() * size, 1.5 + rnd() * 3, 1.5 + rnd() * 2, rnd() * 3, 0, Math.PI * 2);
        ctx.fill();
      }
      break;
    case "water":
      for (let y = 4; y < size; y += 7) {
        stroke(m.color2, 1.5, () => {
          ctx.moveTo(0, y);
          for (let x = 0; x <= size; x += 7)
            ctx.quadraticCurveTo(x + 3.5, y + ((x / 7) % 2 === 0 ? -4 : 4), x + 7, y);
        });
      }
      break;
    default:
      for (let i = 0; i < 60; i++) fill(shade(), 0, rnd() * size, size, 0.7);
  }
}

const cache = new Map<string, HTMLCanvasElement>();
const CACHE_LIMIT = 400;

/** The material's swatch (`SWATCH_PIXELS` square), drawn once per look. */
export function swatchOf(m: Material): HTMLCanvasElement {
  const key = JSON.stringify([
    m.name,
    m.color,
    m.color2,
    m.roughness,
    m.metallic,
    m.opacity,
    m.transmission,
    m.emissionStrength,
    m.pattern,
  ]);
  let canvas = cache.get(key);
  if (canvas !== undefined) return canvas;
  canvas = document.createElement("canvas");
  canvas.width = SWATCH_PIXELS;
  canvas.height = SWATCH_PIXELS;
  const ctx = canvas.getContext("2d");
  if (ctx !== null) {
    if (m.pattern === "none" || m.pattern === "") sphere(ctx, m, SWATCH_PIXELS);
    else pattern(ctx, m, SWATCH_PIXELS);
  }
  if (cache.size >= CACHE_LIMIT) cache.delete(cache.keys().next().value ?? "");
  cache.set(key, canvas);
  return canvas;
}
