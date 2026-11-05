import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { scanSourceForCspHazards } from "./cspSafe.ts";
import { assertCspSafeSources, findCspViolations } from "./scanDirectory.ts";

const rules = (source: string) => scanSourceForCspHazards(source, "x.tsx").map((v) => v.rule);

describe("CSP scanner: Radix Dialog.Overlay", () => {
  it("flags an overlay through the umbrella package, however it is aliased", () => {
    expect(
      rules('import { Dialog as DialogPrimitive } from "radix-ui";\nconst a = <DialogPrimitive.Overlay />;'),
    ).toEqual(["radix-overlay"]);
    expect(rules('import { Dialog } from "radix-ui";\nconst a = <Dialog.Overlay className="x" />;')).toEqual([
      "radix-overlay",
    ]);
  });

  it("flags an overlay from a scoped package, as a namespace or a named import", () => {
    expect(rules('import * as D from "@radix-ui/react-dialog";\nconst a = <D.Overlay />;')).toEqual([
      "radix-overlay",
    ]);
    expect(rules('import { Overlay } from "@radix-ui/react-alert-dialog";\nconst a = <Overlay />;')).toEqual([
      "radix-overlay",
    ]);
  });

  it("lets a dialog without an overlay, and the UI kit's own ModalOverlay, pass", () => {
    expect(
      rules(
        'import { Dialog as DialogPrimitive } from "radix-ui";\nconst a = <DialogPrimitive.Root><ModalOverlay /><DialogPrimitive.Content /></DialogPrimitive.Root>;',
      ),
    ).toEqual([]);
  });

  it("ignores an overlay that no Radix import backs", () => {
    expect(rules("const a = <Dialog.Overlay />;")).toEqual([]);
  });
});

describe("CSP scanner: Radix Select", () => {
  it("flags the import from either package", () => {
    expect(rules('import { Select } from "radix-ui";')).toEqual(["radix-select"]);
    expect(rules('import { Select as S, Popover } from "radix-ui";')).toEqual(["radix-select"]);
    expect(rules('import * as Select from "@radix-ui/react-select";')).toEqual(["radix-select"]);
  });

  it("lets the Popover primitive the UI kit select is built on pass", () => {
    expect(rules('import { Popover as PopoverPrimitive } from "radix-ui";')).toEqual([]);
  });
});

describe("CSP scanner: modal Radix menus", () => {
  it("flags a drop-down or context menu root that is not modal={false}", () => {
    expect(rules('import { DropdownMenu } from "radix-ui";\nconst a = <DropdownMenu.Root open />;')).toEqual([
      "radix-modal-menu",
    ]);
    expect(
      rules(
        'import { ContextMenu as ContextMenuPrimitive } from "radix-ui";\nconst a = <ContextMenuPrimitive.Root {...props} />;',
      ),
    ).toEqual(["radix-modal-menu"]);
    expect(rules('import { Root } from "@radix-ui/react-dropdown-menu";\nconst a = <Root>x</Root>;')).toEqual(
      ["radix-modal-menu"],
    );
  });

  it("lets modal={false} pass, wherever it sits in the tag", () => {
    expect(
      rules(
        'import { DropdownMenu } from "radix-ui";\nconst a = <DropdownMenu.Root modal={false}>x</DropdownMenu.Root>;',
      ),
    ).toEqual([]);
    expect(
      rules(
        'import { ContextMenu as C } from "radix-ui";\nconst a = <C.Root\n  onOpenChange={(open) => set(open)}\n  modal={false}\n  {...props}\n/>;',
      ),
    ).toEqual([]);
  });

  it("does not take the type of a menu root for a tag", () => {
    expect(
      rules(
        'import { ContextMenu as C } from "radix-ui";\nexport function M(props: ComponentProps<typeof C.Root>) { return <C.Root modal={false} {...props} />; }',
      ),
    ).toEqual([]);
  });
});

describe("CSP scanner: the rest", () => {
  it("flags react-remove-scroll", () => {
    expect(rules('import { RemoveScroll } from "react-remove-scroll";')).toEqual(["remove-scroll"]);
  });

  it("ignores comments and reports the line and a fix", () => {
    expect(rules('// import { Select } from "radix-ui";\n/* <Dialog.Overlay /> */')).toEqual([]);
    const found = scanSourceForCspHazards('const a = 1;\nimport { Select } from "radix-ui";\n', "f.tsx");
    expect(found).toHaveLength(1);
    expect(found[0]).toMatchObject({ file: "f.tsx", line: 2, rule: "radix-select" });
    expect(found[0]?.fix).toContain("Popover");
  });
});

describe("ui-kit itself", () => {
  const src = fileURLToPath(new URL("..", import.meta.url));

  it("wraps every Radix primitive in a way that needs no inline style", () => {
    expect(findCspViolations(src)).toEqual([]);
    expect(() => assertCspSafeSources(src)).not.toThrow();
  });

  it("the check really walks the sources (the scanner's own tests contain the patterns)", () => {
    expect(findCspViolations(src, { skipFiles: [] }).length).toBeGreaterThan(0);
  });
});
