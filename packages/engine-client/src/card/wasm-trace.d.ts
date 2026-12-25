// The module `crates/wasm-trace` (see `../wasm-glue.d.ts`), imported as `#wasm-trace` by the card's worker only.
declare module "#wasm-trace" {
  export default function init(options?: { module_or_path: string | URL }): Promise<unknown>;
  export function kernelSource(which: number, living: boolean, copies: boolean): string;
  export function finishRecipe(grade: string, seed: number, always: boolean): Uint32Array;
  export class FinishPlan {
    constructor(width: number, height: number);
    readonly rows: number;
    shrink(from: number, to: number, held: number): Uint32Array;
    maps(needs: number): Uint32Array;
    finish(from: number, to: number, held: number): Uint32Array;
    free(): void;
  }
  export class CardScene {
    constructor(scene: Uint8Array, room: number);
    static forFilm(scene: Uint8Array, room: number, tracks: string): CardScene;
    at(time: number): Uint32Array | undefined;
    takeChanges(): Uint8Array;
    counts(): Uint32Array;
    living(): boolean;
    copies(): boolean;
    takeBuffer(which: number): Uint8Array;
    cameras(): string[];
    retake(scene: Uint8Array): boolean;
    free(): void;
  }
  export class CardView {
    constructor(scene: CardScene, camera: number, width: number, height: number, fixed: boolean);
    static look(
      scene: CardScene,
      pose: Float64Array,
      width: number,
      height: number,
      fixed: boolean,
    ): CardView;
    shareLevel(of: CardView): void;
    agrees(of: CardView): boolean;
    unit(): number;
    setTime(time: number): void;
    setAim(x: number, y: number): void;
    setUntil(scene: CardScene, pose: Float64Array): void;
    settings(
      scene: CardScene,
      seed: number,
      x: number,
      y: number,
      width: number,
      height: number,
      from: number,
      to: number,
      paths: number,
      cache: boolean,
      clean: number,
    ): Uint32Array;
    grade(measured: Float32Array, step: number): Float32Array;
    setLevel(light: Float32Array): void;
    free(): void;
  }
}
