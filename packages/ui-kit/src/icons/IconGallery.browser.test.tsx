import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ICON_NAMES } from "./Icon.tsx";
import { IconGallery } from "./IconGallery.tsx";

const SIZES = [16, 24] as const;

describe("IconGallery", () => {
  it("renders every icon once per size as valid, colour-free 24x24 SVG", () => {
    const { container } = render(<IconGallery sizes={SIZES} />);

    const cells = [...container.querySelectorAll<HTMLElement>("li[data-icon]")];
    const names = cells.map((cell) => cell.dataset.icon);
    expect(names).toHaveLength(ICON_NAMES.length);
    expect(new Set(names).size).toBe(names.length);
    expect([...names].sort()).toEqual([...ICON_NAMES].sort());

    for (const cell of cells) {
      const svgs = [...cell.querySelectorAll<SVGSVGElement>("svg")];
      expect(
        svgs.map((svg) => svg.getAttribute("width")),
        cell.dataset.icon,
      ).toEqual(SIZES.map(String));

      for (const svg of svgs) {
        expect(svg.namespaceURI).toBe("http://www.w3.org/2000/svg");
        expect(svg.getAttribute("viewBox")).toBe("0 0 24 24");
        expect(svg.getAttribute("aria-hidden")).toBe("true");
        expect(svg.getAttribute("stroke")).toBe("currentColor");
        expect(svg.outerHTML).not.toMatch(/#[0-9a-f]{3,8}\b|rgb\(|hsl\(/i);
        expect(svg.querySelectorAll("path, circle, rect").length).toBeGreaterThan(0);
      }
    }
  });

  it("keeps all artwork inside the 24 grid with a safe margin and with visible ink", () => {
    const { container } = render(<IconGallery sizes={[24]} />);
    for (const svg of container.querySelectorAll<SVGSVGElement>("svg")) {
      const name = svg.closest<HTMLElement>("li")?.dataset.icon;
      const box = svg.getBBox();
      // The stroke is 1.5 wide, so geometry within 0.75..23.25 keeps the ink inside the canvas.
      expect(Math.max(box.width, box.height), name).toBeGreaterThan(3);
      expect(box.height + box.width, name).toBeGreaterThan(6);
      expect(box.x, name).toBeGreaterThanOrEqual(0.75 - 0.01);
      expect(box.y, name).toBeGreaterThanOrEqual(0.75 - 0.01);
      expect(box.x + box.width, name).toBeLessThanOrEqual(23.25 + 0.01);
      expect(box.y + box.height, name).toBeLessThanOrEqual(23.25 + 0.01);
    }
  });

  it("paints icons with the inherited text colour", () => {
    const { container } = render(
      <div style={{ color: "rgb(1, 2, 3)" }}>
        <IconGallery sizes={[16]} />
      </div>,
    );
    const path = container.querySelector("svg path");
    expect(path).not.toBeNull();
    if (path) expect(getComputedStyle(path).stroke).toBe("rgb(1, 2, 3)");
  });
});
