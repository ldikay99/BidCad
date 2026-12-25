// Work for the graphics card in short pieces (ADR-0008). The card also draws the user's desktop, so every piece
// is measured, its length follows what the card needed for the last ones, and only a few wait at a time: a
// cancelled picture leaves the card at once.
import type { Card } from "./device.ts";
import { BufferUse, COMPUTE_STAGE, MAP_READ } from "./flags.ts";

/** The card's time that one piece of work may take, ms: the desktop stays fluid. */
export const PIECE_MS = 18;
/** Pieces given to the card before the first is done, so that it never idles. */
export const WAITING = 4;
export const COUNTERS_BYTES = 12 * 4;
/** What a scene asks of the kernels besides the usual: materials with layers, forms stored once for many objects. */
export interface Needs {
  living: boolean;
  copies: boolean;
}
export const PLAIN: Needs = { living: false, copies: false };
/** Most bytes on their way to the card at once. */
const WRITE_BYTES = 1 << 25;

export type Access = "uniform" | "read-only-storage" | "storage";
/** A file of kernels: its name, its kernels, and what they see in the order of the bindings. */
export type Kernels = { name: string; which: number; entries: string[]; uses: [string, Access][] };

/** What was done so far. */
export interface Tally {
  rays: number;
  looks: number;
  /** The card's time, ms. */
  ms: number;
  pieces: number;
  longestMs: number;
}

export class Cancelled extends Error {
  override readonly name = "Cancelled";
}
/** The card stopped, was taken away, or refused the work: the picture must be made elsewhere. */
export class CardLost extends Error {
  override readonly name = "CardLost";
}

export interface Done {
  counters: Uint32Array;
  /** The card's time, ms. */
  ms: number;
}

/** What a piece of work is measured with, used again and again. */
interface Meter {
  back: GPUBuffer;
  set: GPUQuerySet | null;
  resolve: GPUBuffer | null;
}

export class Work {
  readonly card: Card;
  readonly tally: Tally = { rays: 0, looks: 0, ms: 0, pieces: 0, longestMs: 0 };
  /** Why nothing more can be done here. */
  lost: string | null = null;
  readonly #shader: (which: number, needs: Needs) => string;
  readonly #buffers = new Map<string, GPUBuffer>();
  readonly #pipelines = new Map<string, GPUComputePipeline>();
  readonly #layouts = new Map<string, { layout: GPUBindGroupLayout; uses: string[] }>();
  readonly #meters: Meter[] = [];
  readonly #idle: Meter[] = [];
  /** When the last piece was seen to be done, for cards that do not tell their time. */
  #seen = 0;

  constructor(card: Card, shader: (which: number, needs: Needs) => string) {
    this.card = card;
    this.#shader = shader;
    card.device.lost.then((i) => {
      this.lost ??= i.message || "the graphics card stopped";
    });
    // An error of the driver leaves wrong pictures: the card is not to be trusted with this.
    card.device.addEventListener("uncapturederror", (e) => {
      this.lost ??= e.error.message;
    });
    this.buffer("counters", COUNTERS_BYTES, BufferUse.STORAGE | BufferUse.COPY_SRC);
  }

  /** Make a buffer, in place of the one of this name. */
  buffer(name: string, size: number, usage: number): GPUBuffer {
    this.#buffers.get(name)?.destroy();
    const b = this.card.device.createBuffer({
      label: name,
      size: Math.max(16, Math.ceil(size / 16) * 16),
      usage: usage | BufferUse.COPY_DST,
    });
    this.#buffers.set(name, b);
    return b;
  }

  named(name: string): GPUBuffer {
    const b = this.#buffers.get(name);
    if (!b) throw new Error(`no buffer ${name}`);
    return b;
  }

  drop(name: string): void {
    this.#buffers.get(name)?.destroy();
    this.#buffers.delete(name);
  }

  /** `to`: the byte of the buffer where it begins. */
  write(name: string, data: Uint32Array | Uint8Array | Float32Array, to = 0): void {
    const bytes = new Uint8Array(data.buffer as ArrayBuffer, data.byteOffset, data.byteLength);
    // In parts: each is held a second time on its way.
    for (let at = 0; at < bytes.length; at += WRITE_BYTES)
      this.card.device.queue.writeBuffer(this.named(name), to + at, bytes.subarray(at, at + WRITE_BYTES));
  }

  /** Compile kernels. `picture` adds a texture that they draw into. */
  async compile(k: Kernels, picture?: GPUTextureFormat, needs: Needs = PLAIN): Promise<void> {
    const { device } = this.card;
    const visibility = COMPUTE_STAGE;
    const entries: GPUBindGroupLayoutEntry[] = k.uses.map(([, type], binding) => ({
      binding,
      visibility,
      buffer: { type },
    }));
    if (picture) entries.push({ binding: entries.length, visibility, storageTexture: { format: picture } });
    const layout = device.createBindGroupLayout({ label: k.name, entries });
    this.#layouts.set(k.name, { layout, uses: k.uses.map(([b]) => b) });
    const module = device.createShaderModule({ label: k.name, code: this.#shader(k.which, needs) });
    await Promise.all(
      k.entries.map(async (entryPoint) => {
        const p = await device.createComputePipelineAsync({
          label: entryPoint,
          layout: device.createPipelineLayout({ bindGroupLayouts: [layout] }),
          compute: { module, entryPoint },
        });
        this.#pipelines.set(entryPoint, p);
      }),
    );
  }

  /** What a file of kernels works on; `other` stands in for buffers by name. */
  group(
    kernels: string,
    other: Record<string, GPUBuffer | GPUBufferBinding> = {},
    picture?: GPUTextureView,
  ): GPUBindGroup {
    const l = this.#layouts.get(kernels);
    if (!l) throw new Error(`no kernels ${kernels}`);
    const entries: GPUBindGroupEntry[] = l.uses.map((b, binding) => {
      const buffer = other[b] ?? this.named(b);
      return { binding, resource: "buffer" in buffer ? buffer : { buffer } };
    });
    if (picture) entries.push({ binding: entries.length, resource: picture });
    return this.card.device.createBindGroup({ layout: l.layout, entries });
  }

  /** Workgroups of a kernel: so many, or as many as the row `at` of the buffer `args` says. */
  run(
    pass: GPUComputePassEncoder,
    group: GPUBindGroup,
    kernel: string,
    n: number | [number, number] | { at: number },
  ): void {
    const p = this.#pipelines.get(kernel);
    if (!p) throw new Error(`no kernel ${kernel}`);
    pass.setPipeline(p);
    pass.setBindGroup(0, group);
    if (typeof n === "number") pass.dispatchWorkgroups(n);
    else if (Array.isArray(n)) pass.dispatchWorkgroups(...n);
    else pass.dispatchWorkgroupsIndirect(this.named("args"), n.at * 16);
  }

  #meter(): Meter {
    const free = this.#idle.pop();
    if (free) return free;
    const { device, clock } = this.card;
    const { MAP_READ, COPY_DST, COPY_SRC, QUERY_RESOLVE } = BufferUse;
    const m: Meter = {
      back: device.createBuffer({ size: COUNTERS_BYTES + 16, usage: MAP_READ | COPY_DST }),
      set: clock ? device.createQuerySet({ type: "timestamp", count: 2 }) : null,
      resolve: clock ? device.createBuffer({ size: 16, usage: QUERY_RESOLVE | COPY_SRC }) : null,
    };
    this.#meters.push(m);
    return m;
  }

  /** One piece of work: the counters after it and how long the card needed. */
  async piece(
    record: (pass: GPUComputePassEncoder) => void,
    after?: (e: GPUCommandEncoder) => void,
  ): Promise<Done> {
    if (this.lost !== null) throw new CardLost(this.lost);
    const { device } = this.card;
    const m = this.#meter();
    const e = device.createCommandEncoder();
    const pass = e.beginComputePass(
      m.set
        ? { timestampWrites: { querySet: m.set, beginningOfPassWriteIndex: 0, endOfPassWriteIndex: 1 } }
        : {},
    );
    record(pass);
    pass.end();
    after?.(e);
    e.copyBufferToBuffer(this.named("counters"), 0, m.back, 0, COUNTERS_BYTES);
    if (m.set && m.resolve) {
      e.resolveQuerySet(m.set, 0, 2, m.resolve, 0);
      e.copyBufferToBuffer(m.resolve, 0, m.back, COUNTERS_BYTES, 16);
    }
    const from = performance.now();
    device.queue.submit([e.finish()]);
    await this.#arrive(m.back);
    const view = m.back.getMappedRange();
    const counters = new Uint32Array(view.slice(0, COUNTERS_BYTES));
    const now = performance.now();
    let ms = now - Math.max(from, this.#seen);
    this.#seen = now;
    if (m.set) {
      const [a = 0n, b = 0n] = new BigUint64Array(view.slice(COUNTERS_BYTES));
      if (b > a) ms = Number(b - a) / 1e6;
    }
    m.back.unmap();
    this.#idle.push(m);
    this.tally.ms += ms;
    this.tally.pieces += 1;
    this.tally.longestMs = Math.max(this.tally.longestMs, ms);
    return { counters, ms };
  }

  async #arrive(b: GPUBuffer): Promise<void> {
    try {
      await b.mapAsync(MAP_READ);
    } catch (e) {
      throw new CardLost(this.lost ?? String(e));
    }
    if (this.lost !== null) throw new CardLost(this.lost);
  }

  /** Make buffers; false when the card has no room for them. */
  async fits(make: () => void): Promise<boolean> {
    const { device } = this.card;
    device.pushErrorScope("out-of-memory");
    device.pushErrorScope("validation");
    let ok = true;
    try {
      make();
    } catch {
      ok = false;
    }
    const errors = await Promise.all([device.popErrorScope(), device.popErrorScope()]);
    return ok && errors.every((e) => e === null);
  }

  /** A copy of a buffer. */
  async read(from: GPUBuffer, size = from.size): Promise<ArrayBuffer> {
    const { device } = this.card;
    const back = device.createBuffer({ size, usage: BufferUse.MAP_READ | BufferUse.COPY_DST });
    const e = device.createCommandEncoder();
    e.copyBufferToBuffer(from, 0, back, 0, size);
    device.queue.submit([e.finish()]);
    await this.#arrive(back);
    const out = back.getMappedRange().slice(0);
    back.destroy();
    return out;
  }

  dispose(): void {
    for (const b of this.#buffers.values()) b.destroy();
    this.#buffers.clear();
    for (const m of this.#meters) {
      m.back.destroy();
      m.set?.destroy();
      m.resolve?.destroy();
    }
  }
}
