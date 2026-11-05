// What the canvas shows while the engine starts, when the start is slow, when it fails (Retry), and
// when a failed first start is restarted by the engine client.
import type { FakeEngine } from "@bidcad/engine-client/testing";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";
import { EngineProvider } from "../../engine/EngineProvider.tsx";
import { createLocalHost, HostProvider } from "../../host/index.ts";
import { BidCadScope } from "../../scope/BidCadScope.tsx";
import { EngineStatus } from "./EngineStatus.tsx";

beforeEach(() => resetStorage());

const host = () => screen.getByTestId("canvas-host");

/** Just the status card over a session, with a short "slow" threshold. */
function renderStatus(engine: FakeEngine, slowAfterMs: number) {
  const local = createLocalHost();
  render(
    <BidCadScope locale="en">
      <HostProvider value={local}>
        <EngineProvider host={local} factory={() => engine}>
          <EngineStatus slowAfterMs={slowAfterMs} />
        </EngineProvider>
      </HostProvider>
    </BidCadScope>,
  );
}

describe("engine startup status", () => {
  it("names the startup phase while the engine starts, and goes away once it is ready", async () => {
    const engine = workbenchEngine({ deferredStartup: true });
    render(<BidCadWorkbench locale="en" engine={() => engine} />);
    expect(await screen.findByText("Starting the drawing engine…")).toBeTruthy();
    expect(screen.getByText("Step 1 of 4: Loading the engine")).toBeTruthy();
    expect(host().dataset.engine).toBe("starting");
    expect(host().dataset.enginePhase).toBe("worker");
    act(() => engine.emitStartup("wasm"));
    expect(await screen.findByText("Step 2 of 4: Preparing the engine")).toBeTruthy();
    expect(host().dataset.enginePhase).toBe("wasm");
    act(() => engine.emitStartup("engine"));
    expect(await screen.findByText("Step 3 of 4: Creating the drawing")).toBeTruthy();
    act(() => engine.finishStartup());
    await waitFor(() => expect(host().dataset.engine).toBe("ready"));
    expect(screen.queryByTestId("engine-status")).toBeNull();
    expect(screen.queryByText("Starting the drawing engine…")).toBeNull();
  });

  it("says a slow start is still going instead of leaving a dead canvas", async () => {
    const engine = workbenchEngine({ deferredStartup: true });
    renderStatus(engine, 50);
    act(() => engine.emitStartup("wasm"));
    expect(
      await screen.findByText(/taking longer than usual, probably because the computer is busy/),
    ).toBeTruthy();
    // Still starting: no Retry (restarting a slow start would only make it slower).
    expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
  });

  it("shows why the engine could not start and starts it again on Retry", async () => {
    const failing = workbenchEngine({ startupError: new Error("The engine did not start in time.") });
    const working = workbenchEngine();
    const engines = [failing, working];
    render(<BidCadWorkbench locale="en" engine={() => engines.shift() ?? working} />);
    expect(await screen.findByText("The drawing engine could not start.")).toBeTruthy();
    expect(screen.getByText("The engine did not start in time.")).toBeTruthy();
    expect(host().dataset.engine).toBe("failed");
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(host().dataset.engine).toBe("ready"));
    expect(failing.terminated).toBe(true);
    expect(engines).toHaveLength(0);
    // The new engine gets a canvas of its own (the first went to the engine that failed).
    await waitFor(() => expect(working.canvases).toHaveLength(1));
    await waitFor(() => expect(working.callsOf("registry.commands").length).toBeGreaterThan(0));
    expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
  });

  it("finishes the setup when a failed first start is restarted by the engine (regression)", async () => {
    // Before, the first start's rejection marked the engine failed although its restart came up, and
    // the setup that follows the first start (the registry, the startup drawing) never ran.
    const engine = workbenchEngine({ deferredStartup: true });
    render(<BidCadWorkbench locale="en" engine={() => engine} />);
    await screen.findByText("Starting the drawing engine…");
    act(() => engine.restartStartup(new Error("The engine did not start in time.")));
    // Still starting (attempt 2), not "recovering": there was no drawing to recover.
    await waitFor(() => expect(host().dataset.engine).toBe("starting"));
    expect(screen.queryByText("The drawing engine could not start.")).toBeNull();
    act(() => {
      engine.emitRecovered({ replayed: 0, skipped: [], needsCanvas: true });
      engine.finishStartup();
    });
    await waitFor(() => expect(host().dataset.engine).toBe("ready"));
    await waitFor(() => expect(engine.callsOf("registry.commands").length).toBeGreaterThan(0));
    // A new canvas for the restarted worker, and no "your work was restored" notice.
    await waitFor(() => expect(engine.canvases).toHaveLength(2));
    expect(screen.queryByText(/your work was restored/)).toBeNull();
  });
});

describe("canvas that cannot draw (QA1-001)", () => {
  it("says so when no GPU context and no 2D fallback could be made, until something draws", async () => {
    const engine = workbenchEngine();
    render(<BidCadWorkbench locale="en" engine={() => engine} />);
    await waitFor(() => expect(host().dataset.engine).toBe("ready"));
    act(() => engine.emitGpu({ state: "connecting" }));
    expect(screen.queryByTestId("engine-status")).toBeNull();
    act(() => engine.emitGpu({ state: "failed", message: "no GPU adapter: none" }));
    expect(await screen.findByText("This browser cannot draw the canvas.")).toBeTruthy();
    expect(screen.getByText(/Your drawing is safe and every command still works/)).toBeTruthy();
    expect(screen.getByTestId("engine-status").dataset.reason).toBe("canvas");
    // The raw renderer error is not shown, and the retries that follow keep the message up.
    expect(screen.queryByText(/no GPU adapter/)).toBeNull();
    act(() => engine.emitGpu({ state: "connecting" }));
    expect(screen.getByText("This browser cannot draw the canvas.")).toBeTruthy();
    expect(host().dataset.gpu).toBe("connecting");
    act(() => engine.emitGpu({ state: "ready", backend: "canvas2d", adapter: "Canvas 2D", samples: 1 }));
    await waitFor(() => expect(screen.queryByTestId("engine-status")).toBeNull());
    expect(host().dataset.gpu).toBe("ready");
    expect(host().dataset.gpuBackend).toBe("canvas2d");
  });

  it("says so when the browser cannot hand the canvas to the engine", async () => {
    const engine = workbenchEngine();
    renderStatusCanvasFailed(engine);
    expect(await screen.findByText("This browser cannot draw the canvas.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
  });
});

function renderStatusCanvasFailed(engine: FakeEngine) {
  const local = createLocalHost();
  render(
    <BidCadScope locale="en">
      <HostProvider value={local}>
        <EngineProvider host={local} factory={() => engine}>
          <EngineStatus canvasFailed />
        </EngineProvider>
      </HostProvider>
    </BidCadScope>,
  );
}
