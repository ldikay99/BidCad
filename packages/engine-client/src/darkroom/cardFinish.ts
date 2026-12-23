// Kept light becomes pictures on the graphics card, outside the path tracer (`../card/finisher.ts`).
import { PICTURE_FORMAT } from "../card/developer.ts";
import { openCard } from "../card/device.ts";
import { Finisher, type FinishModule } from "../card/finisher.ts";
import { BufferUse, TextureUse } from "../card/flags.ts";
import { Work } from "../card/work.ts";

export class CardFinish {
  readonly name: string;
  readonly #work: Work;
  readonly #finisher: Finisher;
  #texture: GPUTexture | null = null;
  #canvas: { canvas: OffscreenCanvas; context: GPUCanvasContext } | null = null;
  /** Whose light is on the card. */
  #on: object | null = null;

  private constructor(work: Work, module: FinishModule) {
    this.#work = work;
    this.name = work.card.name || "WebGPU";
    this.#finisher = new Finisher(work, module);
  }

  /** Rejects when no card can do it. */
  static async open(module: FinishModule, source: () => string): Promise<CardFinish> {
    const work = new Work(await openCard(), source);
    await Finisher.compile(work);
    return new CardFinish(work, module);
  }

  get alive(): boolean {
    return this.#work.lost === null;
  }

  /** The picture as a bitmap; `null` when the card has no room for it. */
  async picture(
    light: Uint8Array,
    width: number,
    height: number,
    grade: string,
    seed: number,
  ): Promise<ImageBitmap | null> {
    const w = this.#work;
    const { device, maxBinding } = w.card;
    if (light.byteLength > maxBinding || Math.max(width, height) > device.limits.maxTextureDimension2D)
      return null;
    if (this.#on !== light) {
      const { STORAGE, COPY_SRC, COPY_DST } = TextureUse;
      const fits = await w.fits(() => {
        w.buffer("kept", light.byteLength, BufferUse.STORAGE);
        this.#finisher.room(width, height);
        if (this.#texture?.width === width && this.#texture.height === height) return;
        this.#texture?.destroy();
        this.#texture = device.createTexture({
          size: [width, height],
          format: PICTURE_FORMAT,
          usage: STORAGE | COPY_SRC | COPY_DST,
        });
      });
      if (!fits) {
        this.#on = null;
        return null;
      }
      w.write("kept", light);
      this.#finisher.forget();
      this.#on = light;
    }
    const texture = this.#texture as GPUTexture;
    await this.#finisher.finish(w.named("kept"), texture, this.#finisher.always(grade, seed));
    const { canvas, context } = this.#screen(width, height);
    const e = device.createCommandEncoder();
    e.copyTextureToTexture({ texture }, { texture: context.getCurrentTexture() }, [width, height]);
    device.queue.submit([e.finish()]);
    return canvas.transferToImageBitmap();
  }

  #screen(width: number, height: number) {
    if (this.#canvas?.canvas.width === width && this.#canvas.canvas.height === height) return this.#canvas;
    const canvas = new OffscreenCanvas(width, height);
    const context = canvas.getContext("webgpu") as GPUCanvasContext | null;
    if (!context) throw new Error("the browser gives no canvas for the graphics card");
    const { COPY_DST, RENDER } = TextureUse;
    const { device } = this.#work.card;
    context.configure({ device, format: PICTURE_FORMAT, usage: COPY_DST | RENDER, alphaMode: "opaque" });
    this.#canvas = { canvas, context };
    return this.#canvas;
  }

  close(): void {
    this.#finisher.dispose();
    this.#work.dispose();
    this.#texture?.destroy();
    this.#work.card.device.destroy();
  }
}
