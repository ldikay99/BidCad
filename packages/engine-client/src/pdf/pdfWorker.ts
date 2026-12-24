// The worker that reads one PDF file, with a wasm module of its own. A file that brings it down takes nothing
// else along: the page starts another (`reader.ts`).
import init, { PdfFile } from "#wasm-pdf";
import type { PdfWorkerMessage, PdfWorkerRequest } from "./messages.ts";

interface Scope {
  onmessage: ((e: MessageEvent<PdfWorkerRequest>) => void) | null;
  postMessage(message: PdfWorkerMessage, transfer?: Transferable[]): void;
}

const scope = globalThis as unknown as Scope;
let file: PdfFile | null = null;

async function answer(m: PdfWorkerRequest): Promise<void> {
  if (m.type === "open") {
    const module_or_path = m.wasmUrl ?? new URL("../../wasm/bidcad_wasm_pdf_bg.wasm", import.meta.url).href;
    const [bytes] = await Promise.all([m.file.arrayBuffer(), init({ module_or_path })]);
    file = new PdfFile(new Uint8Array(bytes), m.password);
    scope.postMessage({ type: "open", id: m.id, file: JSON.parse(file.summary()) });
    return;
  }
  if (file === null) throw new Error("failed\nThe file is not open.");
  if (m.type === "sheet") {
    const progress = (share: number) => scope.postMessage({ type: "progress", id: m.id, share });
    scope.postMessage({ type: "sheet", id: m.id, sheet: JSON.parse(file.sheet(m.sheet, { progress })) });
    return;
  }
  if (m.type === "convert") {
    const stage = (progress: string) =>
      scope.postMessage({ type: "stage", id: m.id, progress: JSON.parse(progress) });
    const plan = file.convert(JSON.stringify(m.options), { stage }).buffer as ArrayBuffer;
    scope.postMessage({ type: "convert", id: m.id, plan }, [plan]);
    return;
  }
  const picture = file.picture(m.sheet, m.side);
  const { width, height } = picture;
  // A copy of its own memory: wasm-bindgen gives no view of the heap here.
  const pixels = picture.takePixels().buffer as ArrayBuffer;
  picture.free();
  scope.postMessage({ type: "picture", id: m.id, width, height, pixels }, [pixels]);
}

let turn: Promise<void> = Promise.resolve();
scope.onmessage = (e) => {
  const m = e.data;
  turn = turn
    .then(() => answer(m))
    .catch((e: unknown) => {
      // The module stopped: nothing more can be asked of it. The page hears it as a fault of the worker.
      if (e instanceof WebAssembly.RuntimeError) {
        setTimeout(() => {
          throw e;
        });
        return;
      }
      const text = e instanceof Error ? e.message : String(e);
      const at = text.indexOf("\n");
      const [code, message] = at < 0 ? ["failed", text] : [text.slice(0, at), text.slice(at + 1)];
      scope.postMessage({ type: "refused", id: m.id, code, message });
    });
};
