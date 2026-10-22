import { describe, expect, it } from "vitest";
import { createI18n } from "../src/index.ts";

// These assertions are checked by `tsc` (pnpm typecheck): an unknown key must be a compile error.
describe("typed keys", () => {
  it("rejects keys that are not used in the source", () => {
    const i18n = createI18n({ locale: "en" });
    // @ts-expect-error "Aply" is not a known source key
    expect(i18n.t("Aply")).toBe("Aply");
    // @ts-expect-error plural sources are separate from message keys
    expect(i18n.tp("{n} cat|{n} cats", 2)).toBe("2 cats");
    expect(i18n.t("Apply" as never)).toBe("Apply");
  });
});
