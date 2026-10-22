// Embedding must be invisible to the page around it: mounting the workbench next to host elements,
// with its real stylesheet loaded, changes nothing the host can observe.
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { resetStorage } from "../test/helpers.ts";
import { type MountedBidCad, mountBidCad } from "./mount.tsx";
import css from "./styles/workbench.css?inline";

const HOST_HTML = `
  <h1>Host title</h1>
  <h2>Host subtitle</h2>
  <p>Host paragraph with a <a href="#top">link</a> and <strong>strong</strong> text.</p>
  <ul><li>One</li><li>Two</li></ul>
  <button type="button">Host button</button>
  <input value="host input" />
  <select><option>a</option></select>
  <textarea>host text</textarea>
  <table><tbody><tr><td>cell</td></tr></tbody></table>
  <canvas width="10" height="10"></canvas>
  <svg width="10" height="10"></svg>
  <img alt="" width="10" height="10" src="data:image/gif;base64,R0lGODlhAQABAAAAACw=" />
  <div class="flex hidden fixed container relative size-full p-3 text-text bg-panel sr-only">utility look-alikes</div>
  <span class="bidcad-look-alike">other class</span>
`;

const PROPERTIES = [
  "margin-top",
  "margin-right",
  "margin-bottom",
  "margin-left",
  "padding-top",
  "padding-left",
  "font-family",
  "font-size",
  "font-weight",
  "line-height",
  "box-sizing",
  "color",
  "background-color",
  "display",
  "position",
  "list-style-type",
  "text-decoration-line",
  "border-top-width",
  "border-top-style",
  "border-radius",
  "outline-style",
  "text-transform",
  "letter-spacing",
  "vertical-align",
  "overflow-x",
  "opacity",
  "cursor",
  "-webkit-font-smoothing",
] as const;

const CUSTOM_PROPERTIES = [
  "--bc-text",
  "--bc-chrome",
  "--bc-font-ui",
  "--spacing",
  "--tw-translate-x",
  "--tw-border-style",
];

type Snapshot = Record<string, string>;

function snapshot(elements: Iterable<Element>): Snapshot[] {
  return [...elements].map((element) => {
    const style = getComputedStyle(element);
    const values: Snapshot = {};
    for (const name of PROPERTIES) values[name] = style.getPropertyValue(name);
    for (const name of CUSTOM_PROPERTIES) values[name] = style.getPropertyValue(name);
    return values;
  });
}

let host: HTMLElement;
let styleElement: HTMLStyleElement | null = null;
let mounted: MountedBidCad | null = null;
let container: HTMLElement;

const hostElements = () => [document.documentElement, document.body, ...host.querySelectorAll("*")];

function addStylesheet(): void {
  styleElement = document.createElement("style");
  styleElement.textContent = css;
  document.head.append(styleElement);
}

beforeEach(() => {
  resetStorage();
  host = document.createElement("div");
  host.id = "host-page";
  host.innerHTML = HOST_HTML;
  document.body.append(host);
  container = document.createElement("div");
  container.id = "bidcad-container";
  document.body.append(container);
});

afterEach(() => {
  mounted?.unmount();
  mounted = null;
  styleElement?.remove();
  styleElement = null;
  host.remove();
  container.remove();
  resetStorage();
});

describe("embedding next to a host page", () => {
  it("leaves the computed style of every host element unchanged", async () => {
    const before = snapshot(hostElements());

    addStylesheet();
    mounted = mountBidCad(container, { locale: "en", theme: "light" });
    await screen.findByRole("menubar", { name: "Main menu" });

    const after = snapshot(hostElements());
    expect(after).toEqual(before);
  });

  it("keeps margin, font-family and box-sizing of the host body and paragraph exactly as before", async () => {
    const paragraph = host.querySelector("p");
    const read = () => {
      const body = getComputedStyle(document.body);
      const p = getComputedStyle(paragraph as HTMLElement);
      return [body.margin, body.fontFamily, body.boxSizing, p.margin, p.fontFamily, p.boxSizing];
    };
    const before = read();
    addStylesheet();
    mounted = mountBidCad(container, { locale: "en" });
    await screen.findByRole("menubar");
    expect(read()).toEqual(before);
    // The browser default, not BidCad's reset, is what the host still sees.
    expect(getComputedStyle(paragraph as HTMLElement).boxSizing).toBe("content-box");
  });

  it("defines no custom property on the host page", async () => {
    addStylesheet();
    mounted = mountBidCad(container, { locale: "en" });
    await screen.findByRole("menubar");
    for (const element of [document.documentElement, document.body, host]) {
      const style = getComputedStyle(element);
      for (const name of CUSTOM_PROPERTIES) expect(style.getPropertyValue(name), name).toBe("");
    }
    expect(CSS.supports("color", "var(--bc-text)")).toBe(true);
  });

  it("does not touch the attributes of <html>, <body> or the host elements", async () => {
    const attributes = (element: Element) =>
      element
        .getAttributeNames()
        .sort()
        .map((n) => `${n}=${element.getAttribute(n)}`);
    const before = [document.documentElement, document.body, host].map(attributes);
    addStylesheet();
    mounted = mountBidCad(container, { locale: "en", theme: "dark" });
    await screen.findByRole("menubar");
    await userEvent.click(screen.getByRole("button", { name: "Switch to light theme" }));
    expect([document.documentElement, document.body, host].map(attributes)).toEqual(before);
  });

  it("writes only bidcad: keys to storage and adds no global variable", async () => {
    const globalsBefore = new Set(Object.keys(window));
    const keysBefore = new Set(Object.keys(localStorage));
    mounted = mountBidCad(container, { locale: "en", theme: "dark" });
    await screen.findByRole("menubar");
    await userEvent.click(screen.getByRole("button", { name: "Switch to light theme" }));
    const written = Object.keys(localStorage).filter((key) => !keysBefore.has(key));
    expect(written.length).toBeGreaterThan(0);
    for (const key of written) expect(key.startsWith("bidcad:"), key).toBe(true);
    expect(Object.keys(window).filter((key) => !globalsBefore.has(key))).toEqual([]);
  });

  it("restores the document exactly when unmounted", async () => {
    const bodyChildren = () =>
      [...document.body.children].map((child) => child.id || child.className || child.tagName);
    const before = bodyChildren();
    const headBefore = document.head.childElementCount;
    addStylesheet();
    mounted = mountBidCad(container, { locale: "en" });
    await screen.findByRole("menubar");
    expect(bodyChildren().length).toBeGreaterThan(before.length);
    mounted.unmount();
    mounted = null;
    styleElement?.remove();
    styleElement = null;
    expect(bodyChildren()).toEqual(before);
    expect(document.head.childElementCount).toBe(headBefore);
  });

  it("gives BidCad's own elements the reset the host does not get", async () => {
    addStylesheet();
    mounted = mountBidCad(container, { locale: "en" });
    const menubar = await screen.findByRole("menubar");
    const root = container.querySelector<HTMLElement>(".bidcad-root");
    expect(getComputedStyle(menubar).boxSizing).toBe("border-box");
    expect(getComputedStyle(root as HTMLElement).fontFamily).toContain("system-ui");
    expect(getComputedStyle(root as HTMLElement).fontSize).toBe("12px");
  });
});
