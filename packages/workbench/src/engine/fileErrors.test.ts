import { describe, expect, it } from "vitest";
import { FILE_ERROR_CODES, fileErrorCode, openFailureOf, printable } from "./fileErrors.ts";

describe("openFailureOf", () => {
  it("picks the reason of a stable error code first", () => {
    for (const [code, reason] of Object.entries(FILE_ERROR_CODES)) {
      expect(openFailureOf(`invalid parameters for \`open\`: [${code}] whatever follows`)).toBe(reason);
    }
  });

  it("lets a known code win over the words around it", () => {
    expect(openFailureOf("[dxf.truncated] line 1: bad group code `x`")).toBe("truncated");
  });

  it("knows the parser messages that carry no code yet", () => {
    expect(openFailureOf("line 1: bad group code `\u0000%Jo`")).toBe("notDrawing");
    expect(openFailureOf("unexpected end of file in ENTITIES")).toBe("truncated");
    expect(openFailureOf("the file is empty")).toBe("empty");
    expect(openFailureOf("file exceeds the limit of 256 MB")).toBe("tooBig");
  });

  it("falls back to the general reason for anything else, including an unknown code", () => {
    expect(openFailureOf("something odd happened")).toBe("unreadable");
    expect(openFailureOf("[dxf.brand_new_code] something odd")).toBe("unreadable");
    expect(openFailureOf("")).toBe("unreadable");
  });
});

describe("fileErrorCode", () => {
  it("reads a dotted lower-case code in brackets", () => {
    expect(fileErrorCode("failed [dxf.bad_group_code] at line 3")).toBe("dxf.bad_group_code");
    expect(fileErrorCode("array[0] is not a code")).toBeNull();
    expect(fileErrorCode("no code here")).toBeNull();
  });
});

describe("printable", () => {
  it("replaces control bytes and cuts long text", () => {
    expect(printable("a\u0000b\u0001c\nd")).toBe("a?b?c\nd");
    expect(printable("x".repeat(500), 10)).toBe(`${"x".repeat(10)}…`);
  });
});
