import { describe, expect, it } from "vitest";
import {
  formatsFor,
  initialValues,
  modeOf,
  optionsFrom,
  previewOptions,
  problem,
  sizeText,
  validName,
  withExtension,
  withFormat,
  withLayout,
} from "./model.ts";

describe("Export dialog model", () => {
  it("opens on the space shown, as PDF under the drawing's name", () => {
    expect(initialValues(null, "Plan.dxf")).toMatchObject({
      format: "pdf",
      layout: "Model",
      area: "extents",
      scale: "fit",
      name: "Plan.pdf",
    });
    expect(initialValues("Sheet 1", "Plan.dwg")).toMatchObject({
      layout: "Sheet 1",
      area: "layout",
      scale: "setup",
    });
    expect(initialValues("model", "")).toMatchObject({ layout: "Model", name: "Drawing.pdf" });
  });

  it("plot offers the sheet formats, export every format", () => {
    expect(formatsFor("plot")).toEqual(["pdf", "png", "svg"]);
    expect(formatsFor("export")).toEqual(["pdf", "png", "svg", "dxf"]);
    expect(modeOf("plot")).toBe("plot");
    expect(modeOf("preview")).toBe("plot");
    expect(modeOf("pdf")).toBe("export");
    expect(modeOf(undefined)).toBe("export");
  });

  it("the file name follows the format", () => {
    const v = withFormat(initialValues(null, "Plan"), "png");
    expect(v.name).toBe("Plan.png");
    expect(withExtension("a.b.svg", "dxf")).toBe("a.b.dxf");
    expect(withExtension("", "pdf")).toBe("Drawing.pdf");
  });

  it("switching spaces keeps what still applies", () => {
    const model = { ...initialValues(null, "Plan"), area: "display" as const };
    const sheet = withLayout(model, "Sheet 1");
    expect(sheet).toMatchObject({ layout: "Sheet 1", area: "layout", scale: "fit" });
    expect(withLayout(sheet, "Model")).toMatchObject({ layout: "Model", area: "extents", scale: "fit" });
    expect(withLayout({ ...sheet, scale: "setup" }, "Model").scale).toBe("fit");
  });

  it("names and windows are checked before exporting", () => {
    expect(validName("plan.pdf")).toBe(true);
    for (const bad of ["", "  ", "a/b.pdf", "a\\b", "x:y", "..", "a\u0001b"])
      expect(validName(bad)).toBe(false);
    const v = initialValues(null, "Plan");
    expect(problem(v)).toBeNull();
    expect(problem({ ...v, name: "" })).toBe("name");
    expect(problem({ ...v, area: "window" })).toBe("window");
    expect(
      problem({
        ...v,
        area: "window",
        window: [
          [0, 0],
          [1, 1],
        ],
      }),
    ).toBeNull();
    // DXF has no area.
    expect(problem({ ...v, format: "dxf", area: "window" })).toBeNull();
  });

  it("the options leave out what the page setup decides", () => {
    const v = initialValues(null, "Plan");
    expect(optionsFrom(v)).toEqual({
      format: "pdf",
      name: "Plan.pdf",
      layout: "Model",
      area: "extents",
      scale: "fit",
    });
    expect(
      optionsFrom({
        ...v,
        format: "png",
        paper: "A3",
        orientation: "landscape",
        scale: "1:50",
        lineweights: "off",
        dpi: "600",
      }),
    ).toEqual({
      format: "png",
      name: "Plan.pdf".replace(".pdf", ".png"),
      layout: "Model",
      area: "extents",
      paper: "A3",
      landscape: true,
      scale: "1:50",
      lineweights: false,
      dpi: 600,
    });
    const sheet = withLayout(v, "Sheet 1");
    expect(optionsFrom({ ...sheet, scale: "setup" })).toEqual({
      format: "pdf",
      name: "Plan.pdf",
      layout: "Sheet 1",
      area: "layout",
    });
    expect(optionsFrom({ ...v, format: "dxf", version: "R2010", binary: true })).toEqual({
      format: "dxf",
      name: "Plan.dxf",
      version: "R2010",
      binary: true,
    });
    expect(optionsFrom({ ...v, format: "dxf" })).toEqual({ format: "dxf", name: "Plan.dxf" });
  });

  it("the preview is a small PNG of the same sheet", () => {
    const v = { ...initialValues(null, "Plan"), paper: "A1", orientation: "portrait" as const };
    expect(previewOptions(v)).toMatchObject({ format: "png", dpi: 72, paper: "A1", landscape: false });
    expect(previewOptions({ ...v, format: "dxf" }).format).toBe("png");
  });

  it("sizes read like people say them", () => {
    expect(sizeText(512)).toBe("512 B");
    expect(sizeText(12_800)).toBe("13 KB");
    expect(sizeText(3.4 * 1024 * 1024)).toBe("3.4 MB");
  });
});
