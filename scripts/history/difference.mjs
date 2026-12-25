// The difference between two versions of a drawing as BidCad writes them (ASCII DXF), object by object.

/** The objects of a DXF text: pieces that each begin with a group code 0. */
export function pieces(text) {
  const out = [];
  const mark = text.includes("\r\n") ? "\n  0\r\n" : "\n  0\n";
  let from = 0;
  for (;;) {
    const at = text.indexOf(mark, from);
    if (at < 0) break;
    out.push(text.slice(from, at + 1));
    from = at + 1;
  }
  out.push(text.slice(from));
  return out;
}

/**
 * A difference that a browser can make by itself: runs of objects that are in the base, and new text.
 * `browser.mjs` sends this function to a worker as text: it uses nothing but `pieces`.
 */
export function objectDiff(base, next) {
  const [a, b] = [pieces(base), pieces(next)];
  const where = new Map();
  a.forEach((p, i) => {
    if (!where.has(p)) where.set(p, i);
  });
  const ops = [];
  let run = null;
  let text = [];
  const flush = () => {
    if (run) ops.push([run.from, run.count]);
    if (text.length) ops.push(text.join(""));
    run = null;
    text = [];
  };
  for (const p of b) {
    if (run && a[run.from + run.count] === p) run.count += 1;
    else {
      const i = where.get(p);
      if (i === undefined) {
        if (run) flush();
        text.push(p);
      } else {
        flush();
        run = { from: i, count: 1 };
      }
    }
  }
  flush();
  return JSON.stringify(ops);
}
export function objectPatch(base, diff) {
  const a = pieces(base);
  return JSON.parse(diff)
    .map((op) => (typeof op === "string" ? op : a.slice(op[0], op[0] + op[1]).join("")))
    .join("");
}

/**
 * The DXF writer numbers tables, dictionaries and the like after the last object of the drawing, so one new
 * object changes the owner in every other. This gives each of them a number made from its kind and name,
 * that does not move, as a format of our own with the engine's identities would: it shows what that saves.
 */
export function steady(text) {
  const end = text.includes("\r\n") ? "\r\n" : "\n";
  const lines = text.split(end);
  const HANDLES = new Set(["  5", "105", "320", "330", "340", "350", "360", "390"]);
  const records = [];
  let first = Number.POSITIVE_INFINITY;
  let tables = false;
  let now = null;
  for (let i = 0; i + 1 < lines.length; i += 2) {
    const [code, value] = [lines[i], lines[i + 1]];
    if (code === "  0") records.push((now = { kind: value }));
    else if (code === "  2" && now?.kind === "SECTION") tables = value === "TABLES";
    else if (code === "  2" && now) now.name ??= value;
    else if ((code === "  5" || code === "105") && now && now.handle === undefined) {
      now.handle = value;
      if (tables) first = Math.min(first, Number.parseInt(value, 16));
    }
  }
  const names = new Map();
  const seen = new Map();
  for (const { kind, name, handle } of records) {
    if (handle === undefined || Number.parseInt(handle, 16) < first) continue;
    const key = `${kind}/${name ?? ""}`;
    const n = seen.get(key) ?? 0;
    seen.set(key, n + 1);
    let hash = 2166136261;
    for (const c of `${key}/${n}`) hash = Math.imul(hash ^ c.codePointAt(0), 16777619) >>> 0;
    names.set(handle, hash.toString(16).toUpperCase());
  }
  for (let i = 0; i + 1 < lines.length; i += 2) {
    if (HANDLES.has(lines[i])) lines[i + 1] = names.get(lines[i + 1]) ?? lines[i + 1];
  }
  return lines.join(end);
}
