import { describe, expect, it } from "vitest";
import {
  type AttributeDef,
  type AttributeRow,
  attributeOperations,
  attributeValues,
  blocksFromEngine,
  DEFAULT_INSERT,
  filterBlocks,
  insertParams,
  listingFromEngine,
  previewFrom,
  referenceFromProperties,
  rowsFromListing,
  scaleParam,
  scaleValid,
} from "./model.ts";

describe("blocks", () => {
  it("reads blocks.list and filters by name", () => {
    const blocks = blocksFromEngine({
      blocks: [
        { name: "Door", entities: 4, base: [0, 0], description: "A door", dynamic: false },
        { name: "Window", entities: 6, description: "", dynamic: true },
        { entities: 1 },
      ],
    });
    expect(blocks).toEqual([
      { name: "Door", entities: 4, description: "A door", dynamic: false, preview: null },
      { name: "Window", entities: 6, description: "", dynamic: true, preview: null },
    ]);
    expect(filterBlocks(blocks, " OOR ").map((b) => b.name)).toEqual(["Door"]);
    expect(filterBlocks(blocks, "").length).toBe(2);
    expect(blocksFromEngine(null)).toEqual([]);
  });
});

describe("block previews", () => {
  const PNG = "data:image/png;base64,iVBORw0KGgo=";

  it("accepts an image data URL and nothing else", () => {
    expect(previewFrom(PNG)).toBe(PNG);
    expect(previewFrom("data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=")).not.toBeNull();
    expect(previewFrom("data:text/html;base64,PGI+")).toBeNull();
    expect(previewFrom("https://example.test/x.png")).toBeNull();
    expect(previewFrom("javascript:alert(1)")).toBeNull();
    expect(previewFrom(`data:image/png;base64,${"A".repeat(200_001)}`)).toBeNull();
    expect(previewFrom(7)).toBeNull();
    expect(previewFrom(undefined)).toBeNull();
  });

  it("is read from blocks.list", () => {
    expect(blocksFromEngine({ blocks: [{ name: "Door", entities: 1, preview: PNG }] })[0]?.preview).toBe(PNG);
  });
});

describe("insertParams", () => {
  it("maps the dialog's values to INSERT", () => {
    expect(insertParams({ ...DEFAULT_INSERT, name: "Door", rotation: 90 }, [10, 20])).toEqual({
      name: "Door",
      at: [10, 20],
      scale: 1,
      rotation: 90,
      explode: false,
    });
  });

  it("sends one scale factor, or X and Y when they differ", () => {
    expect(scaleParam({ uniform: true, scaleX: 2, scaleY: 5 })).toBe(2);
    expect(scaleParam({ uniform: false, scaleX: 2, scaleY: 3 })).toEqual([2, 3]);
    expect(scaleParam({ uniform: false, scaleX: 2, scaleY: 2 })).toBe(2);
    expect(insertParams({ ...DEFAULT_INSERT, name: "B", explode: true }, [0, 0]).explode).toBe(true);
  });

  it("refuses a scale of zero before the engine does", () => {
    expect(scaleValid({ uniform: true, scaleX: 0, scaleY: 1 })).toBe(false);
    expect(scaleValid({ uniform: false, scaleX: 1, scaleY: 0 })).toBe(false);
    expect(scaleValid({ uniform: true, scaleX: 1, scaleY: 0 })).toBe(true);
  });
});

const DEFS: AttributeDef[] = [
  { tag: "NAME", prompt: "Name?", default: "x", invisible: false, constant: false, height: 0.2, layer: "0" },
  { tag: "ROOM", prompt: "Room?", default: "", invisible: false, constant: false, height: 0.2, layer: "0" },
  { tag: "PRICE", prompt: "Price?", default: "0", invisible: true, constant: false, height: 0.2, layer: "0" },
];

describe("battman", () => {
  it("reads the listing", () => {
    const listing = listingFromEngine({
      block: "Door",
      references: 3,
      attributes: [
        {
          tag: "NAME",
          prompt: "Name?",
          default: "x",
          invisible: true,
          constant: false,
          height: 0.5,
          layer: "A",
        },
      ],
    });
    expect(listing).toEqual({
      block: "Door",
      references: 3,
      attributes: [
        {
          tag: "NAME",
          prompt: "Name?",
          default: "x",
          invisible: true,
          constant: false,
          height: 0.5,
          layer: "A",
        },
      ],
    });
  });

  it("sends nothing when nothing changed", () => {
    expect(
      attributeOperations(
        "Door",
        DEFS,
        rowsFromListing({ block: "Door", attributes: DEFS, references: 0 }),
        true,
      ),
    ).toEqual([]);
  });

  it("maps an edit, a rename and a removal to battman calls", () => {
    const rows: AttributeRow[] = rowsFromListing({ block: "Door", attributes: DEFS, references: 0 });
    const [name, , price] = rows;
    if (name === undefined || price === undefined) throw new Error("rows");
    const edited = [{ ...name, tag: "TITLE", prompt: "Title?", invisible: true }, price];
    expect(attributeOperations("Door", DEFS, edited, true)).toEqual([
      { name: "Door", action: "remove", tag: "ROOM", sync: true },
      {
        name: "Door",
        action: "edit",
        tag: "NAME",
        newTag: "TITLE",
        prompt: "Title?",
        invisible: true,
        sync: true,
      },
    ]);
    expect(attributeOperations("Door", DEFS, edited, false).every((op) => op.sync === false)).toBe(true);
  });

  it("sends the new order with the final tags when definitions move", () => {
    const rows = rowsFromListing({ block: "Door", attributes: DEFS, references: 0 });
    const [a, b, c] = rows;
    if (a === undefined || b === undefined || c === undefined) throw new Error("rows");
    expect(attributeOperations("Door", DEFS, [c, { ...a, tag: "TITLE" }, b], true)).toEqual([
      { name: "Door", action: "edit", tag: "NAME", newTag: "TITLE", sync: true },
      { name: "Door", action: "order", order: ["PRICE", "TITLE", "ROOM"], sync: true },
    ]);
  });
});

describe("the attributes of a block reference", () => {
  const answer = {
    count: 1,
    objects: [
      {
        handle: "4F",
        type: "Block Reference",
        geometry: {
          type: "insert",
          block: "Door",
          attribs: [
            {
              tag: "NAME",
              invisible: false,
              constant: false,
              text: {
                value: "A1",
                height: 0.2,
                rotation: Math.PI / 2,
                widthFactor: 1,
                oblique: 0,
                style: "Standard",
              },
              props: { layer: "Text" },
            },
            {
              tag: "FIXED",
              invisible: true,
              constant: true,
              text: { value: "K", height: 0.3, rotation: 0, widthFactor: 0.8, oblique: 15, style: "Notes" },
            },
          ],
        },
      },
    ],
  };

  it("reads the reference with its attributes", () => {
    const ref = referenceFromProperties(answer);
    expect(ref?.handle).toBe("4F");
    expect(ref?.block).toBe("Door");
    expect(ref?.attributes[0]).toMatchObject({ tag: "NAME", value: "A1", rotation: 90, layer: "Text" });
    expect(ref?.attributes[1]).toMatchObject({ tag: "FIXED", constant: true, widthFactor: 0.8, layer: "" });
  });

  it("finds no reference in other objects", () => {
    expect(referenceFromProperties({ objects: [{ handle: "1", type: "Line", geometry: {} }] })).toBeNull();
    expect(
      referenceFromProperties({
        objects: [
          { handle: "1", type: "Block Reference", geometry: { type: "insert", block: "B", attribs: [] } },
        ],
      }),
    ).toBeNull();
  });

  it("sends attedit with the values that changed and never a constant's", () => {
    const ref = referenceFromProperties(answer);
    if (ref === null) throw new Error("no reference");
    expect(attributeValues(ref.handle, ref.attributes, ref.attributes)).toBeNull();
    const after = ref.attributes.map((a) => ({ ...a, value: `${a.value}!` }));
    expect(attributeValues(ref.handle, ref.attributes, after)).toEqual({
      handle: "4F",
      values: { NAME: "A1!" },
    });
  });
});
