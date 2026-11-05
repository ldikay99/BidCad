import { act, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { doc, workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { renderWithEngine } from "../../../test/render.tsx";
import { pageTitle } from "./DocumentTitle.tsx";

beforeEach(() => {
  resetStorage();
  document.title = "BidCad";
});

describe("pageTitle", () => {
  it("names the drawing in front, with a marker while it has unsaved changes", () => {
    expect(pageTitle({ title: "Plan.dxf", dirty: false })).toBe("Plan.dxf – BidCad");
    expect(pageTitle({ title: "Plan.dxf", dirty: true })).toBe("* Plan.dxf – BidCad");
  });

  it("is the product name alone with no drawing or no name", () => {
    expect(pageTitle(null)).toBe("BidCad");
    expect(pageTitle({ title: "  ", dirty: true })).toBe("BidCad");
  });
});

describe("the page title (QA1-029)", () => {
  it("follows the drawing in front and its unsaved state, and is restored when the workbench goes", async () => {
    const { engine, view } = await renderWithEngine(workbenchEngine());
    act(() => {
      engine.pushDelta({ docs: [doc(0, "A.dxf"), doc(1, "B.dxf")], activeDoc: 0 });
    });
    await waitFor(() => expect(document.title).toBe("A.dxf – BidCad"));
    act(() => {
      engine.pushDelta({ activeDoc: 1 });
    });
    await waitFor(() => expect(document.title).toBe("B.dxf – BidCad"));
    act(() => {
      engine.pushDelta({ docs: [doc(0, "A.dxf"), doc(1, "B.dxf", { dirty: true })] });
    });
    await waitFor(() => expect(document.title).toBe("* B.dxf – BidCad"));
    act(() => {
      engine.pushDelta({ docs: [], activeDoc: null });
    });
    await waitFor(() => expect(document.title).toBe("BidCad"));
    act(() => {
      engine.pushDelta({ docs: [doc(0, "C.dxf")], activeDoc: 0 });
    });
    await waitFor(() => expect(document.title).toBe("C.dxf – BidCad"));
    view.unmount();
    expect(document.title).toBe("BidCad");
  });
});
