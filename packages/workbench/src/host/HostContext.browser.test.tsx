import { render, renderHook, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { BidCadScope } from "../scope/BidCadScope.tsx";
import { HostProvider, useHost } from "./HostContext.tsx";
import { createLocalHost } from "./local.ts";
import type { HostBridge } from "./types.ts";

function ShowName() {
  const host = useHost();
  return <output>{host.apiBase ?? "no api base"}</output>;
}

describe("useHost", () => {
  it("returns the bridge provided by the workbench", () => {
    const host: HostBridge = { ...createLocalHost(), apiBase: "/bidcad-api" };
    render(
      <HostProvider value={host}>
        <ShowName />
      </HostProvider>,
    );
    expect(screen.getByRole("status").textContent).toBe("/bidcad-api");
  });

  it("fails clearly outside a workbench", () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    expect(() => renderHook(() => useHost())).toThrow("useHost must be used inside <BidCadWorkbench>");
    vi.restoreAllMocks();
  });

  it("works under a scope too", () => {
    render(
      <BidCadScope locale="en">
        <HostProvider value={createLocalHost()}>
          <ShowName />
        </HostProvider>
      </BidCadScope>,
    );
    expect(screen.getByRole("status").textContent).toBe("no api base");
  });
});
