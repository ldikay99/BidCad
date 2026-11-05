// Printing a print-ready PDF (`openPrintTarget`): the browser's print dialog from a hidden frame where the
// browser can print a PDF in one, a tab where it cannot, the file when neither is possible.
import { afterEach, describe, expect, it, vi } from "vitest";
import { canPrintInFrame, openPrintTarget } from "./files.ts";

const PDF = new Blob(["%PDF-1.4 fake"], { type: "application/pdf" });
/** What a frame can load in the test browser, which has no PDF viewer. */
const PAGE = new Blob(["<p>sheet</p>"], { type: "text/html" });

afterEach(() => {
  vi.restoreAllMocks();
  for (const frame of document.querySelectorAll("iframe[data-print-frame]")) frame.remove();
});

/** The frame's window, with `print` the test can see. */
function stubFrameWindow(print: () => void): void {
  vi.spyOn(HTMLIFrameElement.prototype, "contentWindow", "get").mockReturnValue({
    focus: () => undefined,
    print,
  } as unknown as Window);
}

describe("canPrintInFrame", () => {
  it("needs a PDF viewer and a browser that prints the frame, not the page around it", () => {
    const chromium = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/150.0 Safari/537.36";
    const firefox = "Mozilla/5.0 (X11; Linux x86_64; rv:150.0) Gecko/20100101 Firefox/150.0";
    const safari =
      "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Version/19.0 Safari/605.1.15";
    expect(canPrintInFrame({ userAgent: chromium, pdfViewerEnabled: true })).toBe(true);
    expect(canPrintInFrame({ userAgent: firefox, pdfViewerEnabled: true })).toBe(true);
    expect(canPrintInFrame({ userAgent: chromium, pdfViewerEnabled: false })).toBe(false);
    expect(canPrintInFrame({ userAgent: safari, pdfViewerEnabled: true })).toBe(false);
  });
});

describe("openPrintTarget", () => {
  it("prints from a hidden same-origin frame where the browser can", async () => {
    vi.spyOn(navigator, "pdfViewerEnabled", "get").mockReturnValue(true);
    const open = vi.spyOn(window, "open");
    const print = vi.fn();
    stubFrameWindow(print);
    const target = openPrintTarget();
    // No tab is opened ahead of time.
    expect(open).not.toHaveBeenCalled();
    const route = await target.deliver(PAGE, "Plan.pdf");
    expect(route).toBe("frame");
    expect(print).toHaveBeenCalledTimes(1);
    const frame = document.querySelector<HTMLIFrameElement>("iframe[data-print-frame]");
    expect(frame?.src.startsWith("blob:")).toBe(true);
    expect(frame?.getAttribute("aria-hidden")).toBe("true");
  });

  it("opens its tab when asked, and sends the PDF there where the browser cannot print in a frame", async () => {
    vi.spyOn(navigator, "pdfViewerEnabled", "get").mockReturnValue(false);
    const tab = { location: { href: "" }, close: vi.fn() };
    const open = vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    const target = openPrintTarget();
    expect(open).toHaveBeenCalledTimes(1);
    expect(await target.deliver(PDF, "Plan.pdf")).toBe("tab");
    expect(tab.location.href.startsWith("blob:")).toBe(true);
    expect(document.querySelector("iframe[data-print-frame]")).toBeNull();
  });

  it("closes the tab of a print that was cancelled", () => {
    vi.spyOn(navigator, "pdfViewerEnabled", "get").mockReturnValue(false);
    const tab = { location: { href: "" }, close: vi.fn() };
    vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    openPrintTarget().abandon();
    expect(tab.close).toHaveBeenCalledTimes(1);
  });

  it("falls back to a tab when a security policy refuses the frame", async () => {
    vi.spyOn(navigator, "pdfViewerEnabled", "get").mockReturnValue(true);
    const tab = { location: { href: "" }, close: vi.fn() };
    const open = vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    const print = vi.fn();
    stubFrameWindow(print);
    const target = openPrintTarget();
    const delivered = target.deliver(PDF, "Plan.pdf");
    // The page's policy blocks the frame before it loads.
    document.dispatchEvent(new Event("securitypolicyviolation"));
    expect(await delivered).toBe("tab");
    expect(print).not.toHaveBeenCalled();
    expect(open).toHaveBeenCalledTimes(1);
    expect(document.querySelector("iframe[data-print-frame]")).toBeNull();
  });

  it("downloads the file when the browser refuses the frame and the tab", async () => {
    vi.spyOn(navigator, "pdfViewerEnabled", "get").mockReturnValue(false);
    vi.spyOn(window, "open").mockReturnValue(null);
    const downloads: string[] = [];
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
      downloads.push(this.download);
    });
    expect(await openPrintTarget().deliver(PDF, "Plan.pdf")).toBe("download");
    expect(downloads).toEqual(["Plan.pdf"]);
  });

  it("falls back when printing from the frame throws", async () => {
    vi.spyOn(navigator, "pdfViewerEnabled", "get").mockReturnValue(true);
    const tab = { location: { href: "" }, close: vi.fn() };
    vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    stubFrameWindow(() => {
      throw new Error("blocked");
    });
    expect(await openPrintTarget().deliver(PDF, "Plan.pdf")).toBe("tab");
  });
});
