/** Values that may be inserted into a `{name}` placeholder. */
export type Params = Readonly<Record<string, string | number>>;

const MAX_TEMPLATE_LENGTH = 4096;
const IDENTIFIER = /^[A-Za-z_][A-Za-z0-9_]*$/;

/**
 * Replaces `{name}` placeholders in one linear pass.
 * - `{{` and `}}` produce literal braces.
 * - Inserted values are never re-scanned, so a value containing `{n}` stays literal.
 * - An unknown or malformed placeholder is left as written.
 * - Templates longer than 4096 characters are returned untouched (bounded work).
 */
export function format(template: string, params?: Params): string {
  if (template.length > MAX_TEMPLATE_LENGTH) return template;
  let out = "";
  let i = 0;
  while (i < template.length) {
    const ch = template[i];
    if (ch === "{") {
      if (template[i + 1] === "{") {
        out += "{";
        i += 2;
        continue;
      }
      const close = template.indexOf("}", i + 1);
      if (close !== -1) {
        const name = template.slice(i + 1, close);
        if (IDENTIFIER.test(name)) {
          if (params !== undefined && Object.hasOwn(params, name)) {
            out += String(params[name]);
          } else {
            out += template.slice(i, close + 1);
          }
          i = close + 1;
          continue;
        }
      }
      out += "{";
      i += 1;
      continue;
    }
    if (ch === "}" && template[i + 1] === "}") {
      out += "}";
      i += 2;
      continue;
    }
    out += ch;
    i += 1;
  }
  return out;
}

/** Names of the `{name}` placeholders used by a template (literal braces ignored). */
export function placeholders(template: string): string[] {
  const names = new Set<string>();
  const stripped = template.replaceAll("{{", "").replaceAll("}}", "");
  for (const match of stripped.matchAll(/\{([A-Za-z_][A-Za-z0-9_]*)\}/g)) {
    const name = match[1];
    if (name !== undefined) names.add(name);
  }
  return [...names].sort();
}
