import { EngineError } from "@bidcad/engine-client";
import { describe, expect, it } from "vitest";
import { FILE_ERROR_CODES, fileErrorCode, openFailure, openFailureOf, printable } from "./fileErrors.ts";

/** An open refused by the engine the way the worker reports it (QA1-014). */
function refused(reason: string | undefined, message = "The file could not be read."): EngineError {
  return new EngineError(
    { code: "io", message, command: "open", ...(reason === undefined ? {} : { reason }) },
    null,
  );
}

describe("openFailureOf", () => {
  it("maps every stable file code the engine gives", () => {
    for (const code of [
      "file.empty",
      "file.not-drawing",
      "file.damaged",
      "file.truncated",
      "file.too-large",
      "file.unsupported-type",
      "file.dwg-unreadable",
      "file.svg-invalid",
    ]) {
      expect(FILE_ERROR_CODES[code], code).toBeDefined();
      expect(openFailureOf("whatever the reader said", code)).toBe(FILE_ERROR_CODES[code]);
    }
    expect(openFailureOf("x", "file.empty")).toBe("empty");
    expect(openFailureOf("x", "file.not-drawing")).toBe("notDrawing");
    expect(openFailureOf("x", "file.truncated")).toBe("truncated");
    expect(openFailureOf("x", "file.too-large")).toBe("tooBig");
    expect(openFailureOf("x", "file.damaged")).toBe("unreadable");
  });

  it("lets a known code win over the words of the message", () => {
    expect(openFailureOf("line 1: bad group code `x`", "file.truncated")).toBe("truncated");
  });

  it("knows the messages that come without a code", () => {
    expect(openFailureOf("line 1: bad group code `\u0000%Jo`")).toBe("notDrawing");
    expect(openFailureOf("unexpected end of file in ENTITIES")).toBe("truncated");
    expect(openFailureOf("the file is empty")).toBe("empty");
    expect(openFailureOf("file exceeds the limit of 256 MB")).toBe("tooBig");
  });

  it("falls back to the general reason for anything else, including an unknown code", () => {
    expect(openFailureOf("something odd happened")).toBe("unreadable");
    expect(openFailureOf("something odd", "file.brand-new-code")).toBe("unreadable");
    expect(openFailureOf("something odd", "toString")).toBe("unreadable");
    expect(openFailureOf("")).toBe("unreadable");
  });
});

describe("openFailure", () => {
  it("reads the engine error's stable reason", () => {
    expect(openFailure(refused("file.empty", "The file is empty."))).toBe("empty");
    expect(openFailure(refused("file.not-drawing", "The file is not a DXF drawing."))).toBe("notDrawing");
    expect(openFailure(refused("file.too-large"))).toBe("tooBig");
  });

  it("falls back to the message when the error has no reason", () => {
    expect(openFailure(refused(undefined, "unexpected end of file"))).toBe("truncated");
    expect(openFailure(new Error("the file is empty"))).toBe("empty");
    expect(openFailure("nothing known")).toBe("unreadable");
  });
});

describe("fileErrorCode", () => {
  it("is the error's reason, else null", () => {
    expect(fileErrorCode(refused("file.damaged"))).toBe("file.damaged");
    expect(fileErrorCode(refused(undefined))).toBeNull();
    expect(fileErrorCode({ reason: 5 })).toBeNull();
    expect(fileErrorCode("file.empty")).toBeNull();
    expect(fileErrorCode(null)).toBeNull();
  });
});

describe("printable", () => {
  it("replaces control bytes and cuts long text", () => {
    expect(printable("a\u0000b\u0001c\nd")).toBe("a?b?c\nd");
    expect(printable("x".repeat(500), 10)).toBe(`${"x".repeat(10)}…`);
  });
});
