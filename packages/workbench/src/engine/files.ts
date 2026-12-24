import { type DeliverEvent, type DxfVersion, EngineCrashed, type JsonValue } from "@bidcad/engine-client";
import { NotAvailableYet } from "../host/index.ts";
import type { RecentHandle } from "../recent/backend.ts";
import { RecentFiles } from "../recent/RecentFiles.ts";
import { isPdfName, openPdfImport } from "../workbench/pdf/open.ts";
import { fileErrorCode, type OpenFailure, openFailureOf, printable } from "./fileErrors.ts";
import type { EngineSession } from "./session.ts";
import { activeDocument, addNotice, pushHistory } from "./store.ts";

/** What the person chose for a new drawing; everything left out follows their region. */
export interface NewDrawingSetup {
  units?: "metric" | "imperial";
  /** A drawing scale such as `1:50`, or a name from the scale list. */
  scale?: string;
  /** A paper name for the sheets (`A3`, `Letter`); the engine's own default when left out. */
  paper?: string;
  landscape?: boolean;
}

/**
 * The parameters of the engine's `new` command for a setup: the region always; units, scale, paper and
 * orientation when chosen. The engine gives the sheets their paper as it makes the drawing, which stays
 * an unchanged new drawing.
 */
export function newParams(setup: NewDrawingSetup, locale: string): { [key: string]: JsonValue } {
  return {
    locale,
    ...(setup.units === undefined ? {} : { units: setup.units }),
    ...(setup.scale === undefined || setup.scale === "" ? {} : { scale: setup.scale }),
    ...(setup.paper === undefined || setup.paper === "" ? {} : { paper: setup.paper }),
    ...(setup.landscape === undefined ? {} : { landscape: setup.landscape }),
  };
}

/** DXF versions offered by Save As, newest first. */
export const DXF_VERSIONS: readonly DxfVersion[] = ["R2018", "R2013", "R2010", "R2007", "R2004", "R2000"];

const DXF_MIME = "application/dxf";
const PICKER_TYPES = [{ description: "DXF", accept: { [DXF_MIME]: [".dxf"] } }];
const OPEN_TYPES = [
  {
    description: "Drawings",
    // A PDF plan opens its sheets, to choose which become plans.
    accept: {
      [DXF_MIME]: [".dxf"],
      "application/octet-stream": [".dwg"],
      "application/pdf": [".pdf"],
    },
  },
];

/** The File System Access API where the browser has it (Chromium); not in every DOM typing yet. */
interface WritableFile {
  write(data: ArrayBuffer): Promise<void>;
  close(): Promise<void>;
}
interface FileHandle extends RecentHandle {
  createWritable(): Promise<WritableFile>;
}
interface FilePickers {
  showOpenFilePicker?: (options: {
    types: typeof OPEN_TYPES;
    multiple: boolean;
    excludeAcceptAllOption?: boolean;
  }) => Promise<FileHandle[]>;
  showSaveFilePicker?: (options: {
    suggestedName: string;
    types: typeof PICKER_TYPES;
  }) => Promise<FileHandle>;
}

/** A stored handle can write the file back (every real file handle can; a stored read-only one cannot). */
function isWritableHandle(handle: RecentHandle): handle is FileHandle {
  return "createWritable" in handle && typeof handle.createWritable === "function";
}

function pickers(): FilePickers {
  return globalThis as unknown as FilePickers;
}

function aborted(e: unknown): boolean {
  return e instanceof DOMException && e.name === "AbortError";
}

function message(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/** The file name a drawing is saved under: its title with a `.dxf` extension. */
export function dxfFileName(title: string): string {
  const base = title.trim().replace(/\.(dxf|dwg|svg)$/i, "");
  return `${base === "" ? "Drawing" : base}.dxf`;
}

/** The format of a file by its name, or `null` when the workbench cannot open it. */
export function fileKind(name: string): "dxf" | "dwg" | null {
  const lower = name.toLowerCase();
  if (lower.endsWith(".dxf")) return "dxf";
  if (lower.endsWith(".dwg")) return "dwg";
  return null;
}

/** The MIME type of a file by its extension (drawings, exports; anything else is plain bytes). */
export function mimeOf(name: string): string {
  const ext = /\.([a-z0-9]+)$/i.exec(name)?.[1]?.toLowerCase() ?? "";
  switch (ext) {
    case "dxf":
      return DXF_MIME;
    case "pdf":
      return "application/pdf";
    case "png":
      return "image/png";
    case "svg":
      return "image/svg+xml";
    default:
      return "application/octet-stream";
  }
}

/** Downloads bytes as a file (the fallback where the browser cannot write files). */
export function downloadFile(bytes: ArrayBuffer, name: string, parent: HTMLElement = document.body): void {
  downloadBlob(new Blob([bytes], { type: mimeOf(name) }), name, parent);
}

/** Downloads a file the workbench made (an export) under `name`. */
export function downloadBlob(blob: Blob, name: string, parent: HTMLElement = document.body): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.hidden = true;
  parent.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

// ---------- printing ----------

/** How a print-ready PDF reached the person: the browser's print dialog, a tab to print from, or a file. */
export type PrintRoute = "frame" | "tab" | "download";

/** Safari and the other WebKit browsers print the page around a PDF frame, not the PDF. */
function isWebKit(userAgent: string): boolean {
  return /safari/i.test(userAgent) && !/chrome|chromium|crios|fxios|edg|android/i.test(userAgent);
}

/**
 * The browser can show a PDF in a frame and print that frame: it has a PDF viewer (Chromium, Firefox) and
 * is not WebKit. Without it a tab (or the file) is the way to print.
 */
export function canPrintInFrame(nav: Pick<Navigator, "userAgent" | "pdfViewerEnabled"> = navigator): boolean {
  return nav.pdfViewerEnabled !== false && !isWebKit(nav.userAgent);
}

/** How long a print frame waits for its PDF before the tab route is taken, ms. */
const FRAME_TIMEOUT_MS = 10_000;
/** How long the PDF viewer needs to settle after the frame loaded, ms. */
const FRAME_SETTLE_MS = 300;
const FRAME_LIFETIME_MS = 300_000;

/**
 * Prints `url` (a PDF) from a hidden frame of this page, which is same-origin, so its `print()` is
 * allowed. Resolves `false` when the frame could not show the PDF (a security policy refused it, the viewer
 * is missing, the frame never loaded).
 */
function printInFrame(url: string, parent: HTMLElement): Promise<boolean> {
  return new Promise((resolve) => {
    const frame = document.createElement("iframe");
    frame.setAttribute("data-print-frame", "");
    frame.setAttribute("aria-hidden", "true");
    frame.tabIndex = -1;
    frame.title = "Print";
    // Not display:none: some browsers print nothing from a frame that is not rendered.
    frame.style.cssText =
      "position:fixed;inset-inline-end:0;bottom:0;width:1px;height:1px;border:0;opacity:0;pointer-events:none";
    let settled = false;
    const finish = (ok: boolean) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      document.removeEventListener("securitypolicyviolation", onViolation);
      if (ok) setTimeout(() => frame.remove(), FRAME_LIFETIME_MS);
      else frame.remove();
      resolve(ok);
    };
    const onViolation = () => finish(false);
    const timer = setTimeout(() => finish(false), FRAME_TIMEOUT_MS);
    document.addEventListener("securitypolicyviolation", onViolation);
    frame.addEventListener("load", () => {
      setTimeout(() => {
        try {
          const view = frame.contentWindow;
          if (view === null) {
            finish(false);
            return;
          }
          view.focus();
          view.print();
          finish(true);
        } catch {
          finish(false);
        }
      }, FRAME_SETTLE_MS);
    });
    frame.addEventListener("error", () => finish(false));
    frame.src = url;
    parent.append(frame);
  });
}

/**
 * Where a print-ready PDF goes. Made before the PDF is, in the click that asks for the print: a browser
 * without a PDF frame opens its tab then (a tab opened later is taken for a pop-up and refused).
 */
export interface PrintTarget {
  /** Hands the PDF to the print dialog, the tab or a download. */
  deliver(blob: Blob, name: string): Promise<PrintRoute>;
  /** The print was cancelled or failed: closes the tab opened for it. */
  abandon(): void;
}

export function openPrintTarget(parent: HTMLElement = document.body): PrintTarget {
  const inFrame = canPrintInFrame();
  const tab = inFrame ? null : window.open("", "_blank");
  return {
    async deliver(blob, name) {
      const url = URL.createObjectURL(blob);
      const release = () => setTimeout(() => URL.revokeObjectURL(url), FRAME_LIFETIME_MS);
      if (inFrame && (await printInFrame(url, parent))) {
        release();
        return "frame";
      }
      // The frame failed, or there is none: a tab, the one opened in the click or a new one.
      try {
        const view = tab ?? window.open(url, "_blank");
        if (view !== null) {
          if (tab !== null) view.location.href = url;
          release();
          return "tab";
        }
      } catch {
        // A tab that cannot be navigated is as good as none: the file comes next.
      }
      downloadBlob(blob, name, parent);
      URL.revokeObjectURL(url);
      return "download";
    },
    abandon() {
      try {
        tab?.close();
      } catch {
        // Already closed.
      }
    },
  };
}

/**
 * New, Open, Save, Save As and Close for one workbench. Standalone, files come from and go to the local
 * disk (File System Access API, else `<input type=file>` and downloads); embedded, the host bridge
 * loads and stores them.
 */
export class FileActions {
  readonly #session: EngineSession;
  /** The `<input type=file>` fallback (rendered by `FileInput`). */
  fileInput: HTMLInputElement | null = null;
  /** Where downloads attach their temporary link (inside the workbench). */
  downloadParent: HTMLElement | null = null;
  /** Files opened or saved through the File System Access API, by document uid. */
  readonly #handles = new Map<string, FileHandle>();

  /** The recently opened and saved local files (only used when files are local). */
  readonly recent: RecentFiles;
  /**
   * The locale tag whose region picks the units of a new drawing (`en-GB` is metric): the workbench keeps
   * it current, see `startupLocale`.
   */
  locale = "en";

  constructor(session: EngineSession, recent: RecentFiles = new RecentFiles()) {
    this.#session = session;
    this.recent = recent;
  }

  /** Remembers a local file in the recent list; the list never gets in the way of opening or saving. */
  #remember(name: string, how: "opened" | "saved", handle?: FileHandle): void {
    if (!this.#session.localFiles) return;
    void this.recent.note(name, how, handle).catch(() => undefined);
  }

  get #store() {
    return this.#session.store;
  }

  #fail(code: "openFailed" | "saveFailed", e: unknown, name?: string): void {
    if (e instanceof EngineCrashed) return;
    if (code === "openFailed") {
      // A person gets the reason and what to do; the engine's own text stays behind "Details".
      const technical = printable(message(e));
      addNotice(this.#store, {
        code,
        reason: openFailureOf(technical, fileErrorCode(e)),
        technical,
        ...(name === undefined ? {} : { detail: name }),
        tone: "error",
      });
      return;
    }
    addNotice(this.#store, {
      code,
      detail: name === undefined ? message(e) : `${name}: ${message(e)}`,
      tone: "error",
    });
  }

  #cannotOpen(name: string, reason: OpenFailure): void {
    addNotice(this.#store, { code: "openFailed", reason, detail: name, tone: "error" });
  }

  /**
   * A new drawing through the engine's `new` command. Without a setup it takes the person's region (the
   * locale the workbench was given) for its units, as the first drawing does; a setup names units, a scale
   * and a paper size. Resolves `true` when the drawing was made.
   */
  async newDrawing(setup: NewDrawingSetup = {}): Promise<boolean> {
    try {
      await this.createDrawing(setup);
      return true;
    } catch (e) {
      if (!(e instanceof EngineCrashed)) pushHistory(this.#store, [{ text: message(e), kind: "error" }]);
      return false;
    }
  }

  /** `newDrawing` for a caller that shows the engine's refusal itself (the New Drawing dialog). */
  async createDrawing(setup: NewDrawingSetup): Promise<void> {
    await this.#session.runCommand("new", newParams(setup, this.locale));
  }

  /** File > Open: the host's drawing, the browser's file picker, or the file input. */
  async open(): Promise<void> {
    if (!this.#session.localFiles) {
      await this.loadFromHost();
      return;
    }
    const show = pickers().showOpenFilePicker;
    if (show === undefined) {
      this.fileInput?.click();
      return;
    }
    let handles: FileHandle[];
    try {
      handles = await show({ types: OPEN_TYPES, multiple: true });
    } catch (e) {
      if (!aborted(e)) this.fileInput?.click();
      return;
    }
    for (const handle of handles) {
      try {
        await this.openFile(await handle.getFile(), handle);
      } catch (e) {
        this.#fail("openFailed", e, handle.name);
      }
    }
  }

  /** The host's drawing (embedded mode). */
  async loadFromHost(): Promise<void> {
    try {
      const drawing = await this.#session.host.loadDrawing();
      if (drawing) await this.openBytes(drawing.bytes, drawing.name);
    } catch (e) {
      addNotice(this.#store, { code: "hostLoadFailed", detail: message(e), tone: "error" });
    }
  }

  /** Files the operating system launched the installed app with (handles with read access granted). */
  async openLaunched(handles: readonly RecentHandle[]): Promise<void> {
    for (const handle of handles) {
      try {
        await this.openFile(await handle.getFile(), isWritableHandle(handle) ? handle : undefined);
      } catch (e) {
        this.#fail("openFailed", e, handle.name);
      }
    }
  }

  /** Files chosen with the file input or dropped on the canvas. */
  async openFiles(files: Iterable<File>): Promise<void> {
    for (const file of files) await this.openFile(file);
  }

  async openFile(file: File, handle?: FileHandle): Promise<void> {
    // A PDF is not read into the engine: its own window shows the sheets.
    if (isPdfName(file.name)) {
      openPdfImport(this.#session, file);
      return;
    }
    // Said before the first byte: the engine may be busy, and a large file takes long to read.
    this.#store.setState({ waiting: { stage: "reading", done: 0, total: 0 } });
    try {
      let bytes: ArrayBuffer;
      try {
        bytes = await file.arrayBuffer();
      } catch (e) {
        this.#fail("openFailed", e, file.name);
        return;
      }
      await this.openBytes(bytes, file.name, handle);
    } finally {
      this.#store.setState({ waiting: null });
    }
  }

  async openBytes(bytes: ArrayBuffer, name: string, handle?: FileHandle): Promise<void> {
    if (isPdfName(name)) {
      openPdfImport(this.#session, new File([bytes], name, { type: "application/pdf" }));
      return;
    }
    const kind = fileKind(name);
    if (kind === "dwg") {
      addNotice(this.#store, { code: "dwgNeedsServer", detail: name, tone: "info" });
      return;
    }
    if (kind === null) {
      addNotice(this.#store, { code: "unsupportedFile", detail: name, tone: "error" });
      return;
    }
    if (bytes.byteLength === 0) {
      this.#cannotOpen(name, "empty");
      return;
    }
    try {
      const reply = await this.#session.call("doc.open", { name, restore: false }, { bytes });
      if (reply.value.warnings.length > 0) {
        addNotice(this.#store, {
          code: "fileWarnings",
          detail: reply.value.warnings.join("; "),
          tone: "info",
        });
      }
      const doc = this.#store.getState().docs.find((d) => d.index === reply.value.index);
      if (doc && handle) this.#handles.set(doc.uid, handle);
      this.#remember(name, "opened", handle);
    } catch (e) {
      this.#fail("openFailed", e, name);
    }
  }

  /**
   * Opens a file from the recent list. A remembered handle is used (the browser asks for permission again
   * when it has forgotten it); without one the person picks the file again.
   */
  async openRecent(id: string): Promise<void> {
    const result = await this.recent.reopen(id);
    if (result === null) return;
    switch (result.kind) {
      case "file":
        await this.openFile(result.file, isWritableHandle(result.handle) ? result.handle : undefined);
        return;
      case "pick":
        addNotice(this.#store, { code: "recentChooseAgain", detail: result.name, tone: "info" });
        await this.open();
        return;
      case "denied":
        addNotice(this.#store, { code: "recentDenied", detail: result.name, tone: "error" });
        return;
      case "missing":
        addNotice(this.#store, { code: "recentMissing", detail: result.name, tone: "error" });
        return;
    }
  }

  /** File > Save: to the file it came from, else Save As; embedded, a new version in the host. */
  async save(): Promise<void> {
    const doc = activeDocument(this.#store.getState());
    if (doc === null) return;
    if (!this.#session.localFiles) {
      await this.#saveToHost(dxfFileName(doc.title));
      return;
    }
    const handle = this.#handles.get(doc.uid);
    if (handle === undefined) {
      this.requestSaveAs(doc.index, false);
      return;
    }
    try {
      const reply = await this.#session.call("doc.save", { name: handle.name, binary: false });
      await this.#write(reply.bytes ?? new ArrayBuffer(0), handle.name, handle);
      addNotice(this.#store, { code: "saved", detail: handle.name, tone: "info" });
      this.#remember(handle.name, "saved", handle);
    } catch (e) {
      this.#fail("saveFailed", e, handle.name);
    }
  }

  async #saveToHost(name: string, version?: DxfVersion): Promise<boolean> {
    try {
      const reply = await this.#session.call(
        "doc.save",
        version === undefined ? { name, binary: false } : { name, version, binary: false },
      );
      await this.#session.host.saveDrawing({ bytes: reply.bytes ?? new ArrayBuffer(0), name, format: "dxf" });
      addNotice(this.#store, { code: "saved", detail: name, tone: "info" });
      return true;
    } catch (e) {
      this.#fail("saveFailed", e, name);
      return false;
    }
  }

  /** File > Save As: the dialog asks for the name and the DXF version. */
  requestSaveAs(index?: number, closeAfter = false): void {
    const doc =
      index === undefined
        ? activeDocument(this.#store.getState())
        : this.#store.getState().docs.find((d) => d.index === index);
    if (!doc) return;
    this.#store.setState({ dialog: { kind: "saveAs", index: doc.index, closeAfter } });
  }

  /**
   * Save As, called from the dialog's button (a user activation, which the save picker needs, so the
   * picker comes first). Resolves `false` when the person cancelled.
   */
  async saveAs(
    index: number,
    name: string,
    version: DxfVersion | null,
    closeAfter: boolean,
  ): Promise<boolean> {
    const fileName = fileKind(name) === "dxf" ? name : dxfFileName(name);
    const s = this.#store.getState();
    const doc = s.docs.find((d) => d.index === index);
    if (!doc) return false;
    let handle: FileHandle | undefined;
    const show = this.#session.localFiles ? pickers().showSaveFilePicker : undefined;
    if (show) {
      try {
        handle = await show({ suggestedName: fileName, types: PICKER_TYPES });
      } catch (e) {
        if (aborted(e)) return false;
        handle = undefined;
      }
    }
    try {
      if (s.activeDoc !== index) await this.#session.call("doc.activate", { index });
      if (!this.#session.localFiles) {
        const ok = await this.#saveToHost(fileName, version ?? undefined);
        if (ok && closeAfter) await this.close(index);
        return ok;
      }
      const savedName = handle?.name ?? fileName;
      const reply = await this.#session.call(
        "doc.save",
        version === null ? { name: savedName, binary: false } : { name: savedName, version, binary: false },
      );
      await this.#write(reply.bytes ?? new ArrayBuffer(0), savedName, handle);
      if (handle) this.#handles.set(doc.uid, handle);
      addNotice(this.#store, { code: "saved", detail: savedName, tone: "info" });
      this.#remember(savedName, "saved", handle);
    } catch (e) {
      this.#fail("saveFailed", e, fileName);
      return false;
    }
    if (closeAfter) await this.close(index);
    return true;
  }

  async #write(bytes: ArrayBuffer, name: string, handle?: FileHandle): Promise<void> {
    if (handle) {
      const writable = await handle.createWritable();
      await writable.write(bytes);
      await writable.close();
      return;
    }
    downloadFile(bytes, name, this.downloadParent ?? document.body);
  }

  /** Closing a tab: asks first when the drawing has unsaved changes. */
  requestClose(index: number): void {
    const doc = this.#store.getState().docs.find((d) => d.index === index);
    if (!doc) return;
    if (doc.dirty) {
      this.#store.setState({ dialog: { kind: "close", index } });
      return;
    }
    void this.close(index);
  }

  async close(index: number): Promise<void> {
    const doc = this.#store.getState().docs.find((d) => d.index === index);
    try {
      await this.#session.call("doc.close", { index });
      if (doc) this.#handles.delete(doc.uid);
    } catch (e) {
      if (!(e instanceof EngineCrashed)) pushHistory(this.#store, [{ text: message(e), kind: "error" }]);
    }
  }

  /** "Save" in the close prompt: save (asking for a name if needed), then close. */
  async saveAndClose(index: number): Promise<void> {
    const doc = this.#store.getState().docs.find((d) => d.index === index);
    if (!doc) return;
    const handle = this.#handles.get(doc.uid);
    if (this.#session.localFiles && handle === undefined) {
      this.requestSaveAs(index, true);
      return;
    }
    if (this.#store.getState().activeDoc !== index) {
      await this.#session.call("doc.activate", { index }).catch(() => undefined);
    }
    await this.save();
    const after = this.#store.getState().docs.find((d) => d.uid === doc.uid);
    if (after && !after.dirty) await this.close(after.index);
  }

  /** Downloads a file the workbench exported (PDF, PNG, SVG, DXF): never the drawing's own file. */
  downloadExport(blob: Blob, name: string): void {
    downloadBlob(blob, name, this.downloadParent ?? document.body);
  }

  /** Where a print-ready PDF goes (call it in the click that asks for the print). */
  printTarget(): PrintTarget {
    return openPrintTarget(this.downloadParent ?? document.body);
  }

  /**
   * A file the engine delivered: the SAVE command typed at the command line (the drawing), or a file a
   * command made (EXPORT, PLOT with a file name), which is only downloaded and never replaces the drawing's
   * own file or goes to the host as a drawing.
   */
  async deliver(event: DeliverEvent): Promise<void> {
    if (fileKind(event.name) === null) {
      downloadFile(event.bytes, event.name, this.downloadParent ?? document.body);
      return;
    }
    if (!this.#session.localFiles) {
      try {
        await this.#session.host.saveDrawing({
          bytes: event.bytes,
          name: event.name,
          format: fileKind(event.name) === "dwg" ? "dwg" : "dxf",
        });
        addNotice(this.#store, { code: "saved", detail: event.name, tone: "info" });
      } catch (e) {
        if (e instanceof NotAvailableYet)
          downloadFile(event.bytes, event.name, this.downloadParent ?? undefined);
        else this.#fail("saveFailed", e, event.name);
      }
      return;
    }
    const doc = activeDocument(this.#store.getState());
    const handle = doc ? this.#handles.get(doc.uid) : undefined;
    try {
      await this.#write(event.bytes, handle?.name ?? event.name, handle);
      this.#remember(handle?.name ?? event.name, "saved", handle);
    } catch (e) {
      this.#fail("saveFailed", e, event.name);
    }
  }
}
