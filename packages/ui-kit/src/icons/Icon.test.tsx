import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ICON_NAMES, ICONS, Icon } from "./Icon.tsx";

const REQUIRED = [
  "line",
  "circle",
  "arc",
  "rectangle",
  "polyline",
  "move",
  "copy",
  "rotate",
  "trim",
  "erase",
  "layers",
  "properties",
  "undo",
  "redo",
  "save",
  "open",
  "new",
  "zoom-extents",
];

describe("icon set", () => {
  it("contains the required icons", () => {
    for (const name of REQUIRED) expect(ICON_NAMES).toContain(name);
  });

  for (const name of ICON_NAMES) {
    it(`${name} is a 24x24 currentColor glyph`, () => {
      const html = renderToStaticMarkup(<Icon name={name} />);
      expect(html).toContain('viewBox="0 0 24 24"');
      expect(html).toContain('stroke="currentColor"');
      expect(html).toContain('aria-hidden="true"');
      expect(html).not.toMatch(/#[0-9a-f]{3,6}|rgb\(/i);
      expect(html).toMatch(/<(path|circle|rect)\b/);
    });
  }

  it("names the icon when a title is given", () => {
    const html = renderToStaticMarkup(<Icon name="line" title="Line" size={16} />);
    expect(html).toContain('role="img"');
    expect(html).toContain("<title>Line</title>");
    expect(html).toContain('width="16"');
    expect(html).not.toContain("aria-hidden");
  });

  it("exposes each glyph as a component", () => {
    expect(Object.keys(ICONS).length).toBe(ICON_NAMES.length);
  });
});
