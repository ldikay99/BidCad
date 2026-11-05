import { describe, expect, it } from "vitest";
import { attachParams, mountPath, validAttach, xrefCall, xrefNameFor, xrefsFromEngine } from "./model.ts";

describe("xrefsFromEngine", () => {
  it("reads the palette rows and treats an unknown status as such", () => {
    const rows = xrefsFromEngine({
      xrefs: [
        {
          name: "site",
          path: "xrefs/site.dxf",
          foundAt: "/v/site.dxf",
          type: "Attach",
          status: "Loaded",
          references: 2,
          objects: 14,
        },
        { name: "grid", path: "grid.dwg", type: "Overlay", status: "Mystery" },
        { path: "nameless.dxf" },
      ],
    });
    expect(rows).toEqual([
      {
        name: "site",
        path: "xrefs/site.dxf",
        foundAt: "/v/site.dxf",
        type: "Attach",
        status: "Loaded",
        references: 2,
        objects: 14,
      },
      {
        name: "grid",
        path: "grid.dwg",
        foundAt: "",
        type: "Overlay",
        status: "Other",
        references: 0,
        objects: 0,
      },
    ]);
    expect(xrefsFromEngine(undefined as never)).toEqual([]);
  });
});

describe("xrefCall", () => {
  it("builds the -xref call of each action", () => {
    expect(xrefCall("reload", "site")).toEqual({
      id: "-xref",
      params: { option: "reload", names: ["site"] },
    });
    expect(xrefCall("unload", "site").params).toEqual({ option: "unload", names: ["site"] });
    expect(xrefCall("detach", "site").params).toEqual({ option: "detach", names: ["site"] });
    expect(xrefCall("bind", "site").params).toEqual({ option: "bind", names: ["site"] });
    expect(xrefCall("bindInsert", "site").params).toEqual({ option: "bind", names: ["site"], insert: true });
    expect(xrefCall("path", "site", "a/b.dxf").params).toEqual({
      option: "path",
      names: ["site"],
      path: "a/b.dxf",
    });
    expect(xrefCall("type", "site", "Overlay").params).toEqual({
      option: "type",
      names: ["site"],
      overlay: true,
    });
    expect(xrefCall("type", "site", "Attach").params).toEqual({
      option: "type",
      names: ["site"],
      overlay: false,
    });
  });
});

describe("attaching", () => {
  it("names the reference after the file and mounts it under /xrefs/", () => {
    expect(xrefNameFor("C:\\jobs\\Site plan.v2.dxf")).toBe("Site plan.v2");
    expect(xrefNameFor("a<b>.dxf")).toBe("a_b_");
    expect(xrefNameFor("noext")).toBe("noext");
    expect(mountPath("Site plan.dxf")).toBe("/xrefs/Site plan.dxf");
    expect(mountPath("we!rd#.dxf")).toBe("/xrefs/we_rd_.dxf");
  });

  it("builds the xattach call and wants a path, a name and a positive scale", () => {
    const values = {
      name: "site",
      path: "xrefs/site.dxf",
      overlay: true,
      at: [1, 2] as const,
      scale: 2,
      rotation: 30,
    };
    expect(attachParams(values)).toEqual({
      path: "xrefs/site.dxf",
      name: "site",
      overlay: true,
      at: [1, 2],
      scale: 2,
      rotation: 30,
    });
    expect(validAttach(values)).toBe(true);
    expect(validAttach({ ...values, path: " " })).toBe(false);
    expect(validAttach({ ...values, name: "" })).toBe(false);
    expect(validAttach({ ...values, scale: 0 })).toBe(false);
  });
});
