import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { BIDCAD_MARK_PATH, BidCadLogo } from "./BidCadLogo.tsx";

describe("BidCadLogo", () => {
  it("renders the mark and the wordmark, reading as the brand name", () => {
    const { container } = render(<BidCadLogo />);
    expect(screen.getByText("Cad").parentElement?.textContent).toBe("BidCad");
    const svg = container.querySelector("svg");
    expect(svg?.getAttribute("viewBox")).toBe("0 0 32 32");
    expect(svg?.getAttribute("aria-hidden")).toBe("true");
  });

  it("offers a mark-only variant that is named for assistive technology", () => {
    render(<BidCadLogo variant="mark" size={16} />);
    const mark = screen.getByRole("img", { name: "BidCad" });
    expect(mark.querySelector("svg")?.getAttribute("width")).toBe("16");
    expect(screen.queryByText("Cad")).toBeNull();
  });

  it("uses only currentColor and keeps the mark inside its tile", () => {
    const { container } = render(<BidCadLogo variant="mark" />);
    const svg = container.querySelector("svg");
    expect(svg?.getAttribute("fill")).toBe("currentColor");
    expect(svg?.outerHTML).not.toMatch(/#[0-9a-f]{3,8}\b|rgb\(|hsl\(/i);
    const box = svg?.getBBox();
    expect(box?.width).toBeCloseTo(28, 0);
    expect(BIDCAD_MARK_PATH.startsWith("M8.5 2h15")).toBe(true);
  });
});
