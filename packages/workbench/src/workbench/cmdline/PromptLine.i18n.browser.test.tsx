import { render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import "../../../test/styles.ts";
import { prompt, workbenchEngine } from "../../../test/engine.ts";
import { resetStorage } from "../../../test/helpers.ts";
import { BidCadWorkbench } from "../../BidCadWorkbench.tsx";

beforeEach(() => resetStorage());

const input = (label: string) => screen.getByRole("textbox", { name: label });

describe("idle prompt", () => {
  it("says Command: in English", async () => {
    const engine = workbenchEngine();
    render(<BidCadWorkbench locale="en" engine={() => engine} />);
    await waitFor(() => expect(input("Command line").parentElement?.textContent).toContain("Command:"));
  });

  it("shows the prompt of a running command as the engine words it", async () => {
    const engine = workbenchEngine();
    render(<BidCadWorkbench locale="en" engine={() => engine} />);
    await waitFor(() => expect(screen.getByTestId("canvas-host").dataset.engine).toBe("ready"));
    engine.pushDelta({ running: "LINE", prompt: prompt("LINE", "Specify first point") });
    await waitFor(() =>
      expect(input("Command line").parentElement?.textContent).toContain("LINE Specify first point:"),
    );
  });
});
