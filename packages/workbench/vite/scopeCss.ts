import { type AtRule, type Container, Declaration, type Node, type Plugin, type Root, Rule } from "postcss";

/** The class every BidCad style is scoped under (the component root and the portal container). */
export const SCOPE_CLASS = ".bidcad-root";

/** Only the workbench stylesheet is scoped; any other stylesheet of the project is left alone. */
const DEFAULT_ENTRY = /[\\/]workbench\.css(?:\?.*)?$/;

/** Prefix of renamed keyframes, so a host animation with the same name can never clash. */
const KEYFRAMES_PREFIX = "bidcad-";

const GLOBAL_SELECTORS = new Set([":root", ":host", ":root, :host", "html", "body"]);
const NON_SCOPED_AT_RULES = new Set(["keyframes", "font-face", "counter-style", "page"]);

export interface ScopeCssOptions {
  /** Which stylesheets are scoped, by absolute path. Defaults to `workbench.css`. */
  entry?: RegExp;
}

/** Scopes one selector under `.bidcad-root`; returns one or two selectors. */
export function scopeSelector(selector: string): string[] {
  const trimmed = selector.trim();
  if (trimmed.startsWith(SCOPE_CLASS)) return [trimmed];
  if (GLOBAL_SELECTORS.has(trimmed)) return [SCOPE_CLASS];
  if (trimmed === "*") return [SCOPE_CLASS, `${SCOPE_CLASS} *`];
  return [`${SCOPE_CLASS} ${trimmed}`];
}

function insideNonScopedAtRule(rule: Rule): boolean {
  let parent: Node | undefined = rule.parent;
  while (parent !== undefined) {
    if (parent.type === "atrule" && NON_SCOPED_AT_RULES.has((parent as AtRule).name.replace(/^-\w+-/, ""))) {
      return true;
    }
    parent = parent.parent;
  }
  return false;
}

/** Cascade layers would put every BidCad rule below any unlayered rule of the host, so they are flattened. */
function flattenLayers(root: Root): void {
  root.walkAtRules("layer", (layer) => {
    if (layer.nodes === undefined) layer.remove();
    else layer.replaceWith(layer.nodes);
  });
}

function renameKeyframes(root: Root): void {
  const renamed = new Map<string, string>();
  root.walkAtRules(/^(?:-\w+-)?keyframes$/, (atRule) => {
    const name = atRule.params.trim();
    if (name.startsWith(KEYFRAMES_PREFIX)) return;
    const next = `${KEYFRAMES_PREFIX}${name}`;
    renamed.set(name, next);
    atRule.params = next;
  });
  if (renamed.size === 0) return;
  root.walkDecls((decl: Declaration) => {
    if (!/^(?:--animate-.+|(?:-\w+-)?animation(?:-name)?)$/.test(decl.prop)) return;
    decl.value = decl.value.replace(/[\w-]+/g, (word) => renamed.get(word) ?? word);
  });
}

/**
 * `@property` registers a custom property for the whole document, which a host could observe (and
 * Tailwind registers dozens of `--tw-*`). The registrations become plain declarations of the same
 * initial values on the scope element and its descendants, which is what Tailwind itself emits for
 * browsers without `@property`.
 */
function inlinePropertyRegistrations(root: Root): void {
  const rule = new Rule({
    selectors: [
      SCOPE_CLASS,
      `${SCOPE_CLASS} *`,
      `${SCOPE_CLASS} ::before`,
      `${SCOPE_CLASS} ::after`,
      `${SCOPE_CLASS} ::backdrop`,
    ],
  });
  if (root.source !== undefined) rule.source = root.source;
  root.walkAtRules("property", (registration) => {
    let initial = "initial";
    registration.walkDecls("initial-value", (decl) => {
      initial = decl.value;
    });
    const declaration = new Declaration({ prop: registration.params.trim(), value: initial });
    // The source location lets later plugins resolve urls relative to the right file.
    if (registration.source !== undefined) declaration.source = registration.source;
    rule.append(declaration);
    registration.remove();
  });
  if (rule.nodes.length > 0) root.prepend(rule);
}

function scopeRules(container: Container): void {
  container.walkRules((rule) => {
    // Nested rules (`&:hover`) are relative to their parent, which is scoped itself.
    if (rule.parent?.type === "rule" || insideNonScopedAtRule(rule)) return;
    const scoped = rule.selectors.flatMap(scopeSelector);
    rule.selectors = [...new Set(scoped)];
  });
}

/**
 * PostCSS plugin that turns the compiled Tailwind stylesheet into one that cannot touch the page it is
 * embedded in: cascade layers are flattened, every selector gets the `.bidcad-root` scope, theme
 * variables move from `:root` to the scope element, and keyframe names are prefixed.
 */
export function bidcadScope(options: ScopeCssOptions = {}): Plugin {
  const entry = options.entry ?? DEFAULT_ENTRY;
  return {
    postcssPlugin: "bidcad-scope",
    Once(root) {
      const file = root.source?.input.file;
      if (file === undefined || !entry.test(file)) return;
      flattenLayers(root);
      renameKeyframes(root);
      inlinePropertyRegistrations(root);
      scopeRules(root);
    },
  };
}
