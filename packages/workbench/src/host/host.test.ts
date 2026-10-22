import { describe, expect, it } from "vitest";
import { createLocalHost, LOCAL_CONTEXT, NotAvailableYet } from "./local.ts";

describe("createLocalHost", () => {
  it("is a single local workspace with full permissions and no account", async () => {
    const context = await createLocalHost().getContext();
    expect(context).toEqual(LOCAL_CONTEXT);
    expect(context.tenantId).toBe("local");
    expect(context.permissions).toEqual(["*"]);
  });

  it("returns a fresh context each time, so callers cannot change the shared one", async () => {
    const host = createLocalHost();
    const first = await host.getContext();
    first.permissions.push("x");
    expect((await host.getContext()).permissions).toEqual(["*"]);
    expect(LOCAL_CONTEXT.permissions).toEqual(["*"]);
  });

  it("has no drawing to load", async () => {
    expect(await createLocalHost().loadDrawing()).toBeNull();
  });

  it("refuses to save with a typed NotAvailableYet error", async () => {
    const drawing = { bytes: new ArrayBuffer(0), name: "a.dxf", format: "dxf" as const };
    const failure = await createLocalHost()
      .saveDrawing(drawing)
      .then(
        () => null,
        (error: unknown) => error,
      );
    expect(failure).toBeInstanceOf(NotAvailableYet);
    expect(failure).toBeInstanceOf(Error);
    expect((failure as NotAvailableYet).feature).toBe("Saving drawings");
    expect((failure as NotAvailableYet).name).toBe("NotAvailableYet");
  });

  it("leaves the optional hooks and apiBase unset", () => {
    const host = createLocalHost();
    expect(host.resolveAsset).toBeUndefined();
    expect(host.onDirtyChange).toBeUndefined();
    expect(host.apiBase).toBeUndefined();
  });
});
