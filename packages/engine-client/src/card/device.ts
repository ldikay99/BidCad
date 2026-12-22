// The graphics card, as the path tracer uses it: WebGPU as every browser that has it guarantees it. What a
// card can do beyond that is used when it is there and never needed.

/** Why the card is not used, in words for the user. */
export class NoCard extends Error {
  override readonly name = "NoCard";
}

export interface Card {
  device: GPUDevice;
  /** Maker and model as far as the browser tells. */
  name: string;
  /** The card tells how long its work took. */
  clock: boolean;
  /** Most bytes that one kernel may see of a buffer. */
  maxBinding: number;
}

/** Limits that are raised when the card allows more: bytes a kernel may see, and bytes of a buffer. */
const RAISED = ["maxStorageBufferBindingSize", "maxBufferSize"] as const;

/** Open the fastest card. Throws `NoCard`. */
export async function openCard(gpu: GPU | undefined = globalThis.navigator?.gpu): Promise<Card> {
  if (!gpu) throw new NoCard("This browser cannot compute on the graphics card.");
  let adapter: GPUAdapter | null = null;
  try {
    adapter = await gpu.requestAdapter({ powerPreference: "high-performance" });
  } catch {
    // The same as none.
  }
  if (!adapter) throw new NoCard("The browser gives no access to a graphics card here.");
  const info = adapter.info;
  if (info?.isFallbackAdapter) throw new NoCard("There is no graphics card, only its imitation.");
  const clock = adapter.features.has("timestamp-query");
  const limits: Record<string, number> = {};
  for (const name of RAISED) limits[name] = adapter.limits[name];
  try {
    const device = await adapter.requestDevice({
      requiredFeatures: clock ? ["timestamp-query"] : [],
      requiredLimits: limits,
    });
    const name = [info?.vendor, info?.architecture, info?.description].filter(Boolean).join(" ");
    return { device, name, clock, maxBinding: device.limits.maxStorageBufferBindingSize };
  } catch (e) {
    throw new NoCard(`The graphics card could not be opened: ${e instanceof Error ? e.message : String(e)}`);
  }
}
