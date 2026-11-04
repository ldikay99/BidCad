import { render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import "../../test/styles.ts";
import { workbenchEngine } from "../../test/engine.ts";
import { resetStorage } from "../../test/helpers.ts";
import { createLocalHost, HostProvider } from "../host/index.ts";
import { BidCadScope, type WorkbenchLocale } from "../scope/BidCadScope.tsx";
import { EngineProvider, useEngineState } from "./EngineProvider.tsx";

beforeEach(() => resetStorage());

function Ready() {
  const ready = useEngineState((s) => s.status === "ready");
  return <p>{ready ? "engine ready" : "engine starting"}</p>;
}

/** Mounts the engine provider with the interface language and the browser locale injected. */
async function mount(language: WorkbenchLocale, browserLocale: string) {
  const engine = workbenchEngine();
  const host = createLocalHost();
  render(
    <BidCadScope locale={language}>
      <HostProvider value={host}>
        <EngineProvider host={host} factory={() => engine} browserLocale={browserLocale}>
          <Ready />
        </EngineProvider>
      </HostProvider>
    </BidCadScope>,
  );
  await screen.findByText("engine ready");
  await waitFor(() => expect(engine.callsOf("registry.commands").length).toBeGreaterThan(0));
  return engine;
}

function newCalls(engine: ReturnType<typeof workbenchEngine>) {
  return engine
    .callsOf("cmd.execute")
    .map((c) => c.params as { id?: string; params?: unknown })
    .filter((p) => p.id === "new");
}

describe("first drawing setup", () => {
  it("runs the startup NEW for a Spanish interface, with the injected region", async () => {
    const engine = await mount("es", "es-MX");
    expect(newCalls(engine)).toEqual([{ id: "new", params: { startup: true, locale: "es-MX" } }]);
  });

  it("gives the Spanish interface the region of the browser's own locale", async () => {
    const engine = await mount("es", "en-US");
    expect(newCalls(engine)).toEqual([{ id: "new", params: { startup: true, locale: "es-US" } }]);
  });

  it("does nothing for an English interface in a US browser", async () => {
    const engine = await mount("en", "en-US");
    expect(newCalls(engine)).toEqual([]);
  });

  it("sets an English interface in a Spanish-region browser up in metric units", async () => {
    const engine = await mount("en", "es-ES");
    expect(newCalls(engine)).toEqual([{ id: "new", params: { startup: true, locale: "en-ES" } }]);
  });
});
