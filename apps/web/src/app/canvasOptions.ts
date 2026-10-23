/** How the renderer uses the canvas (the engine client's `CanvasOptions`). */
export interface CanvasOptions {
  gpu?: "auto" | "webgpu" | "webgl";
  msaa?: 1 | 4;
}

/**
 * The renderer options from the page's address: `?gpu=webgl` forces WebGL2 (`webgpu` and `auto` prefer
 * WebGPU), `?msaa=1` turns multisampling off. For diagnosing GPU trouble and for tests.
 */
export function canvasOptionsFrom(search: string): CanvasOptions {
  const q = new URLSearchParams(search);
  const options: CanvasOptions = {};
  const gpu = q.get("gpu")?.toLowerCase();
  if (gpu === "webgl" || gpu === "webgl2") options.gpu = "webgl";
  else if (gpu === "webgpu" || gpu === "auto") options.gpu = gpu;
  const msaa = q.get("msaa");
  if (msaa === "1") options.msaa = 1;
  else if (msaa === "4") options.msaa = 4;
  return options;
}
