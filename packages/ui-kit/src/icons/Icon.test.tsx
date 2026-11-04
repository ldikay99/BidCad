import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ICON_GROUPS, ICON_NAMES, ICONS, Icon, isIconName } from "./Icon.tsx";
import { iconFor, iconNameFor, knownIconAliases } from "./iconFor.ts";

/** The icon names the command catalogue requires, by group (docs/assets.md lists the same set). */
const REQUIRED: Readonly<Record<string, readonly string[]>> = {
  File: ["new", "open", "save", "save-as", "export", "print", "close"],
  Edit: [
    "undo",
    "redo",
    "cut",
    "copy",
    "paste",
    "erase",
    "select",
    "select-window",
    "select-crossing",
    "quick-select",
  ],
  Draw: [
    "line",
    "polyline",
    "circle",
    "arc",
    "ellipse",
    "rectangle",
    "polygon",
    "spline",
    "point",
    "xline",
    "ray",
    "donut",
    "hatch",
    "gradient",
    "region",
    "boundary",
    "text",
    "mtext",
    "table",
    "revcloud",
    "wipeout",
  ],
  Modify: [
    "move",
    "copy-object",
    "rotate",
    "scale",
    "mirror",
    "stretch",
    "offset",
    "trim",
    "extend",
    "fillet",
    "chamfer",
    "break",
    "join",
    "explode",
    "array-rect",
    "array-polar",
    "array-path",
    "lengthen",
    "align",
    "matchprop",
    "draworder",
  ],
  Annotate: [
    "dim-linear",
    "dim-aligned",
    "dim-angular",
    "dim-radius",
    "dim-diameter",
    "dim-arc",
    "dim-ordinate",
    "dim-baseline",
    "dim-continue",
    "leader",
    "mleader",
    "tolerance",
    "center-mark",
  ],
  Layers: [
    "layers",
    "layer-on",
    "layer-off",
    "freeze",
    "thaw",
    "lock",
    "unlock",
    "isolate",
    "make-current",
    "layer-previous",
  ],
  Blocks: ["block-create", "insert", "block-editor", "attribute", "xref"],
  View: [
    "pan",
    "zoom-window",
    "zoom-extents",
    "zoom-in",
    "zoom-out",
    "zoom-previous",
    "orbit",
    "named-views",
    "viewports",
    "regen",
  ],
  "Status toggles": [
    "grid",
    "snap",
    "ortho",
    "polar",
    "osnap",
    "otrack",
    "dyninput",
    "lineweight",
    "transparency",
    "quick-properties",
    "selection-cycling",
    "annotation-scale",
  ],
  Inquiry: ["distance", "area", "id-point", "list", "measure"],
};

const PANELS = [
  "properties",
  "layers-panel",
  "blocks-panel",
  "tool-palettes",
  "quickcalc",
  "command-line",
  "settings",
  "help",
  "search",
  "plus",
  "minus",
  "chevron-up",
  "chevron-down",
  "chevron-left",
  "chevron-right",
  "more",
  "sun",
  "moon",
  "pin",
  "check",
  "menu",
  "drawings",
  "drafting-aids",
];

describe("icon set", () => {
  it("contains every required icon", () => {
    const required = [...Object.values(REQUIRED).flat(), ...PANELS];
    for (const name of required) expect(ICON_NAMES, name).toContain(name);
  });

  it("has unique names, each listed in exactly one group", () => {
    expect(new Set(ICON_NAMES).size).toBe(ICON_NAMES.length);
    const grouped = Object.values(ICON_GROUPS).flat();
    expect(new Set(grouped).size).toBe(grouped.length);
    expect([...grouped].sort()).toEqual([...ICON_NAMES].sort());
  });

  it("gives every glyph a distinct component with a display name", () => {
    const components = Object.values(ICONS);
    expect(new Set(components).size).toBe(components.length);
    const names = components.map((c) => c.displayName);
    expect(new Set(names).size).toBe(names.length);
    for (const name of names) expect(name).toMatch(/^[A-Z][A-Za-z]+Icon$/);
  });

  for (const name of ICON_NAMES) {
    it(`${name} is a 24x24 currentColor glyph`, () => {
      const html = renderToStaticMarkup(<Icon name={name} />);
      expect(html).toContain('viewBox="0 0 24 24"');
      expect(html).toContain('stroke="currentColor"');
      expect(html).toContain('stroke-width="1.5"');
      expect(html).toContain('stroke-linecap="round"');
      expect(html).toContain('stroke-linejoin="round"');
      expect(html).toContain('aria-hidden="true"');
      expect(html).not.toMatch(/#[0-9a-f]{3,8}\b|rgb\(|rgba\(|hsl\(/i);
      // Every fill/stroke paint is none or currentColor: nothing hard-coded.
      for (const match of html.matchAll(/\b(?:fill|stroke)="([^"]*)"/g)) {
        expect(["none", "currentColor"]).toContain(match[1]);
      }
      expect(html).toMatch(/<(path|circle|rect)\b/);
      expect(html).not.toContain("NaN");
      expect(html).not.toContain("undefined");
    });
  }

  it("names the icon when a title is given", () => {
    const html = renderToStaticMarkup(<Icon name="line" title="Line" size={16} />);
    expect(html).toContain('role="img"');
    expect(html).toContain('aria-label="Line"');
    expect(html).not.toContain("<title>");
    expect(html).toContain('width="16"');
    expect(html).not.toContain("aria-hidden");
  });

  it("recognises icon names", () => {
    expect(isIconName("line")).toBe(true);
    expect(isIconName("not-an-icon")).toBe(false);
    expect(isIconName("toString")).toBe(false);
  });
});

describe("iconFor", () => {
  it("resolves registry names and aliases to components", () => {
    expect(iconFor("line")).toBe(ICONS.line);
    expect(iconFor("PLINE")).toBe(ICONS.polyline);
    expect(iconFor("saveas")).toBe(ICONS["save-as"]);
    expect(iconFor("co")).toBe(ICONS["copy-object"]);
  });

  it("reads dotted catalogue ids", () => {
    expect(iconNameFor("draw.line")).toBe("line");
    expect(iconNameFor("modify.copy_object")).toBe("copy-object");
    expect(iconNameFor("dim.linear")).toBe("dim-linear");
    expect(iconNameFor("view.zoom.extents")).toBe("zoom-extents");
  });

  it("returns undefined for unknown ids", () => {
    expect(iconFor("")).toBeUndefined();
    expect(iconFor("no-such-command")).toBeUndefined();
    expect(iconNameFor("constructor")).toBeUndefined();
    expect(iconNameFor("__proto__")).toBeUndefined();
  });

  it("only aliases real icons", () => {
    for (const alias of knownIconAliases()) expect(iconNameFor(alias), alias).toBeDefined();
  });
});
