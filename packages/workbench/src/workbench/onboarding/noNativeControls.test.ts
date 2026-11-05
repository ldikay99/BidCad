// R-40: the tour, the hints and the sample cards use no native select, datalist, title tooltip or native input type.
import { fileURLToPath } from "node:url";
import { assertNoNativeControlsInSources } from "@bidcad/ui-kit/lint";
import { describe, expect, it } from "vitest";

describe("native controls (R-40) in the onboarding sources", () => {
  it("has none", () => {
    expect(() => assertNoNativeControlsInSources(fileURLToPath(new URL(".", import.meta.url)))).not.toThrow();
  });
});
