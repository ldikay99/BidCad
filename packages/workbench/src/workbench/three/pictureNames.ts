/*
 * Names of picture files made by a pattern: "{drawing} {camera}" and the like. What a file name cannot hold is
 * left out, and two pictures never get the same name.
 */

export const DEFAULT_PATTERN = "{camera}";
export const PATTERN_LIMIT = 120;
/** What can stand in a pattern. */
export const NAME_PARTS = ["drawing", "camera", "number", "date", "size", "look"] as const;
export type NamePart = (typeof NAME_PARTS)[number];

export interface NamedPicture {
  camera: string;
  width: number;
  height: number;
  look: string;
}

/** Letters, digits and what every system takes in a file name. */
export function fileName(text: string): string {
  const clean = text
    .normalize("NFC")
    .replace(/[^\p{L}\p{M}\p{N} ._()+,-]+/gu, " ")
    .replace(/\s+/g, " ")
    // No hidden files, and no end that some systems drop.
    .replace(/^[ .]+|[ .-]+$/g, "")
    .slice(0, 120)
    .trim();
  // Names of devices there.
  return /^(con|prn|aux|nul|com\d|lpt\d)$/i.test(clean) ? `${clean}_` : clean;
}

const two = (n: number) => String(n).padStart(2, "0");

/** One name for each picture, without its ending. An unknown part stays as it was typed. */
export function pictureNames(
  pattern: string,
  drawing: string,
  pictures: readonly NamedPicture[],
  now: Date = new Date(),
): string[] {
  const date = `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
  const digits = String(pictures.length).length;
  const used = new Set<string>();
  return pictures.map((p, i) => {
    const parts: Record<NamePart, string> = {
      drawing: drawing.replace(/\.(dwg|dxf)$/i, ""),
      camera: p.camera,
      number: String(i + 1).padStart(digits, "0"),
      date,
      size: `${p.width}x${p.height}`,
      look: p.look,
    };
    const text = pattern.replace(/\{(\w+)\}/g, (whole, part: string) =>
      Object.hasOwn(parts, part) ? parts[part as NamePart] : whole,
    );
    const name = fileName(text) || fileName(p.camera) || "picture";
    let free = name;
    for (let n = 2; used.has(free.toLowerCase()); n++) free = `${name} (${n})`;
    used.add(free.toLowerCase());
    return free;
  });
}
