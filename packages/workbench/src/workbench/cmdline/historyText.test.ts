import { describe, expect, it } from "vitest";
import { historyLineText } from "./historyText.ts";

describe("historyLineText", () => {
  it("translates the command word of an echo line at display time", () => {
    expect(historyLineText("Command: LINE", "Comando:")).toBe("Comando: LINE");
  });

  it("keeps the English word when the language is English", () => {
    expect(historyLineText("Command: LINE", "Command:")).toBe("Command: LINE");
  });

  it("leaves every other line exactly as the engine wrote it", () => {
    expect(historyLineText("LINE Specify first point:", "Comando:")).toBe("LINE Specify first point:");
    expect(historyLineText("Command:", "Comando:")).toBe("Command:");
    expect(historyLineText("", "Comando:")).toBe("");
  });

  it("does not translate a word that only contains the engine word", () => {
    expect(historyLineText("XCommand: LINE", "Comando:")).toBe("XCommand: LINE");
  });
});
