#!/usr/bin/env node
// Fails when a Mermaid diagram in `docs/` cannot be read.
//
// Usage: node scripts/check-diagrams.mjs [file or folder ...]     (default: docs)
// Exit code: 0 all diagrams are fine, 1 at least one is not or none was found, 2 wrong use.
//
// Mermaid itself is not among our libraries, so this is a parser of our own for a SMALL PART of its language:
// `flowchart`, `sequenceDiagram`, `stateDiagram-v2` and `erDiagram`, written in one way only. What is not in that
// part is refused, also when Mermaid could draw it. So "fine" means: written with forms known to work. It does not
// say that a diagram looks good. Whoever needs another form adds it here, after seeing it drawn on GitHub.
//
// Refused on purpose, besides mistakes:
//   - colours and themes (`style`, `classDef`, `rect`, `%%{init}%%`, ...): they fail in the dark theme;
//   - a text of a flowchart without quotes: brackets, commas and the word `end` break it;
//   - `;` in any text: it ends a statement, and the rest is lost;
//   - a text that begins like a list ("1. ", "- "): it is replaced by an error text in the picture;
//   - a name that nothing explains (a node without text, a participant that was not announced): mostly a typing
//     mistake, which Mermaid would draw as one more box.

import { readdirSync, readFileSync, realpathSync, statSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const NAME = "[A-Za-z][A-Za-z0-9_]*";
const RESERVED = new Set(["end", "graph", "flowchart", "subgraph", "style", "class", "classdef", "linkstyle", "click", "default", "direction", "note", "state"]);
const COLOURS = /^(style|classDef|class|linkStyle|rect|box|cssClass|UpdateElementStyle)\b/;

class Wrong extends Error {}
const wrong = (message) => {
  throw new Wrong(message);
};

/** A name that may be used as such. */
function name(text) {
  if (!new RegExp(`^${NAME}$`).test(text)) wrong(`"${text}" is no name: a letter, then letters, digits and _`);
  if (RESERVED.has(text.toLowerCase())) wrong(`"${text}" is a word of the language and cannot be a name`);
  return text;
}

/** A text that is shown. */
function shown(text, what) {
  const t = text.trim();
  if (t === "") wrong(`${what} is empty`);
  if (t.includes(";")) wrong(`";" in ${what}: it ends the statement, write another sign`);
  if (/^(\d+\.|[-*+])\s/.test(t)) wrong(`${what} begins like a list ("${t.slice(0, 3)}"): it would not be shown`);
  if (/[`{}]/.test(t)) wrong(`"\`", "{" or "}" in ${what}`);
  if (/#/.test(t)) wrong(`"#" in ${what}: it begins a code for a sign`);
  if (/%%/.test(t)) wrong(`"%%" in ${what}: it begins a comment`);
  if (/<(?!br\/?>)/i.test(t) || />/.test(t.replace(/<br\/?>/gi, ""))) wrong(`"<" or ">" in ${what}: only <br/> is allowed`);
  return t;
}

/** A text in double quotes, nothing else. */
function quoted(text, what) {
  const m = /^"([^"]*)"$/.exec(text.trim());
  if (!m) wrong(`${what} needs double quotes around it: ${text.trim()}`);
  return shown(m[1], what);
}

// ---------------------------------------------------------------------------------------------- flowchart

/** Opening and closing signs of the shapes, the longer ones first. */
const SHAPES = [["([", "])"], ["[(", ")]"], ["((", "))"], ["{{", "}}"], ["[[", "]]"], ["[", "]"], ["(", ")"], ["{", "}"]];
const LINK = /^\s+(<-->|-->|---|-\.->|-\.-|==>|===)(?:\|("[^"]*")\|)?\s+/;

function flowchart(head, lines) {
  if (!/^flowchart (TB|TD|BT|LR|RL)$/.test(head)) wrong('the first line is "flowchart" and one of TB, TD, BT, LR, RL');
  const texts = new Map();
  const used = new Map();
  const open = [];
  let nodes = 0;

  /** Reads `name` or `name["text"]` at the start of `s` and gives back the rest. */
  const node = (s, line) => {
    const m = new RegExp(`^${NAME}`).exec(s);
    if (!m) wrong(`a node was expected: ${s}`);
    const id = name(m[0]);
    if (!used.has(id)) used.set(id, line);
    let rest = s.slice(id.length);
    const shape = SHAPES.find(([a]) => rest.startsWith(a));
    if (shape) {
      const t = /^"[^"]*"/.exec(rest.slice(shape[0].length));
      if (!t) wrong(`the text of "${id}" needs double quotes around it`);
      quoted(t[0], `the text of "${id}"`);
      rest = rest.slice(shape[0].length + t[0].length);
      if (!rest.startsWith(shape[1])) wrong(`"${shape[1]}" is missing after the text of "${id}"`);
      rest = rest.slice(shape[1].length);
      if (texts.has(id)) wrong(`"${id}" has a text already, in line ${texts.get(id)}`);
      texts.set(id, line);
      nodes++;
    }
    return rest;
  };

  for (const [line, s] of lines) {
    at(line, () => {
      if (s === "end") return open.length === 0 ? wrong('"end" without a subgraph') : void open.pop();
      if (/^direction (TB|TD|BT|LR|RL)$/.test(s)) return open.length === 0 ? wrong('"direction" outside a subgraph') : undefined;
      const sub = /^subgraph\s+(\S+?)\[(.*)\]$/.exec(s);
      if (sub) {
        const id = name(sub[1]);
        quoted(sub[2], `the title of "${id}"`);
        if (texts.has(id)) wrong(`"${id}" has a text already, in line ${texts.get(id)}`);
        texts.set(id, line);
        open.push(line);
        return;
      }
      if (/^subgraph\b/.test(s)) wrong('write a subgraph as: subgraph name["title"]');
      let rest = node(s, line);
      while (rest.trim() !== "") {
        const also = /^\s+&\s+/.exec(rest);
        const link = also ?? LINK.exec(rest);
        if (!link) wrong(`not understood: ${rest.trim()}`);
        if (link[2] !== undefined) quoted(link[2], "the text of a line");
        rest = node(rest.slice(link[0].length), line);
      }
    });
  }
  if (open.length > 0) at(open.at(-1), () => wrong('this subgraph has no "end"'));
  if (nodes === 0) wrong("there is no node");
  for (const [id, line] of used) if (!texts.has(id)) at(line, () => wrong(`"${id}" has a text nowhere: a typing mistake?`));
}

// ---------------------------------------------------------------------------------------------- sequence

const ARROW = "<<->>|<<-->>|->>|-->>|--x|-x|--\\)|-\\)";

function sequence(head, lines) {
  if (head !== "sequenceDiagram") wrong('the first line is "sequenceDiagram"');
  const known = new Set();
  const active = new Map();
  const open = [];
  let messages = 0;
  const who = (text) => (known.has(text) ? text : wrong(`"${text}" was not announced with "participant" or "actor"`));
  const start = (id) => active.set(id, (active.get(id) ?? 0) + 1);
  const stop = (id) => ((active.get(id) ?? 0) > 0 ? active.set(id, active.get(id) - 1) : wrong(`"${id}" is not active here`));
  const inner = { else: ["alt"], and: ["par"], option: ["critical"] };

  for (const [line, s] of lines) {
    at(line, () => {
      let m;
      if (s === "autonumber") return;
      if (s === "end") return open.length === 0 ? wrong('"end" without a beginning') : void open.pop();
      if ((m = /^(participant|actor)\s+(\S+)(?:\s+as\s+(.+))?$/.exec(s))) {
        const id = name(m[2]);
        if (known.has(id)) wrong(`"${id}" was announced twice`);
        if (m[3] !== undefined) shown(m[3], `the name of "${id}"`);
        return void known.add(id);
      }
      if ((m = /^(activate|deactivate)\s+(\S+)$/.exec(s))) return void (m[1] === "activate" ? start : stop)(who(m[2]));
      if ((m = /^(alt|opt|loop|par|critical|break)(?:\s+(.+))?$/.exec(s))) {
        shown(m[2] ?? "", `the text of "${m[1]}"`);
        return void open.push({ kind: m[1], line });
      }
      if ((m = /^(else|and|option)(?:\s+(.+))?$/.exec(s))) {
        shown(m[2] ?? "", `the text of "${m[1]}"`);
        if (!inner[m[1]].includes(open.at(-1)?.kind)) wrong(`"${m[1]}" belongs into "${inner[m[1]][0]}"`);
        return;
      }
      if ((m = /^Note (?:over ([^:,\s]+)(?:,\s*([^:,\s]+))?|(?:left|right) of ([^:,\s]+)):(.*)$/.exec(s))) {
        for (const id of [m[1], m[2], m[3]]) if (id !== undefined) who(id);
        return void shown(m[4], "the text of a note");
      }
      if ((m = new RegExp(`^(${NAME})(${ARROW})([+-]?)(${NAME}):(.*)$`).exec(s))) {
        who(m[1]);
        who(m[4]);
        shown(m[5], "the text of a message");
        if (m[3] === "+") start(m[4]);
        if (m[3] === "-") stop(m[1]);
        messages++;
        return;
      }
      wrong(`not understood: ${s}`);
    });
  }
  if (open.length > 0) at(open.at(-1).line, () => wrong(`"${open.at(-1).kind}" has no "end"`));
  if (messages === 0) wrong("there is no message");
}

// ---------------------------------------------------------------------------------------------- states

function states(head, lines) {
  if (head !== "stateDiagram-v2") wrong('the first line is "stateDiagram-v2"');
  const texts = new Set();
  const used = new Map();
  const open = [];
  let note = 0;
  let ways = 0;
  const use = (id, line) => {
    if (id === "[*]") return;
    name(id);
    if (!used.has(id)) used.set(id, line);
  };
  const describe = (id) => {
    if (texts.has(name(id))) wrong(`"${id}" has a text already`);
    texts.add(id);
  };
  const plain = (text, what) => (/:/.test(shown(text, what)) ? wrong(`":" in ${what}: write a comma`) : undefined);

  for (const [line, s] of lines) {
    at(line, () => {
      let m;
      if (note > 0) {
        if (s === "end note") note = 0;
        else plain(s, "a note");
        return;
      }
      if (/^direction (TB|BT|LR|RL)$/.test(s)) return;
      if (s === "}") return open.length === 0 ? wrong('"}" without "{"') : void open.pop();
      if ((m = /^state\s+("[^"]*")\s+as\s+([^\s{]+)(\s*\{)?$/.exec(s))) {
        describe(m[2]);
        plain(quoted(m[1], `the text of "${m[2]}"`), `the text of "${m[2]}"`);
        if (m[3]) open.push(line);
        return;
      }
      if ((m = /^state\s+(\S+)\s+<<(choice|fork|join)>>$/.exec(s))) return describe(m[1]);
      if ((m = /^note (?:left|right) of ([^\s:]+)$/.exec(s))) {
        use(m[1], line);
        note = line;
        return;
      }
      if ((m = /^(\[\*\]|[^\s:]+)\s+-->\s+(\[\*\]|[^\s:]+)(?::(.*))?$/.exec(s))) {
        use(m[1], line);
        use(m[2], line);
        if (m[1] === "[*]" && m[2] === "[*]") wrong("from the beginning straight to the end");
        if (m[3] !== undefined) plain(m[3], "the text of an arrow");
        ways++;
        return;
      }
      wrong(`not understood: ${s}`);
    });
  }
  if (note > 0) at(note, () => wrong('this note has no "end note"'));
  if (open.length > 0) at(open.at(-1), () => wrong('this "{" has no "}"'));
  if (ways === 0) wrong("there is no arrow");
  for (const [id, line] of used) if (!texts.has(id)) at(line, () => wrong(`"${id}" has a text nowhere: write state "text" as ${id}`));
}

// ---------------------------------------------------------------------------------------------- tables

function entities(head, lines) {
  if (head !== "erDiagram") wrong('the first line is "erDiagram"');
  let open = 0;
  let count = 0;
  for (const [line, s] of lines) {
    at(line, () => {
      let m;
      if (open > 0) {
        if (s === "}") return void (open = 0);
        m = /^([A-Za-z][A-Za-z0-9_]*)\s+([A-Za-z][A-Za-z0-9_]*)(?:\s+(?:PK|FK|UK)(?:,\s*(?:PK|FK|UK))*)?(?:\s+("[^"]*"))?$/.exec(s);
        if (!m) wrong(`a column is: type name PK "text"; not understood: ${s}`);
        if (m[3] !== undefined) quoted(m[3], "the text of a column");
        return;
      }
      if (/^direction (TB|BT|LR|RL)$/.test(s)) return;
      if ((m = /^(\S+)\s*\{$/.exec(s))) {
        name(m[1]);
        open = line;
        count++;
        return;
      }
      if ((m = /^(\S+)\s+(?:\|o|\|\||\}o|\}\|)(?:--|\.\.)(?:o\||\|\||o\{|\|\{)\s+(\S+)\s*:\s*(.+)$/.exec(s))) {
        name(m[1]);
        name(m[2]);
        quoted(m[3], "the text of a relation");
        count++;
        return;
      }
      wrong(`not understood: ${s}`);
    });
  }
  if (open > 0) at(open, () => wrong('this "{" has no "}"'));
  if (count === 0) wrong("there is no table");
}

// ---------------------------------------------------------------------------------------------- one diagram

/** Adds the number of the line to what is wrong. */
function at(line, work) {
  try {
    return work();
  } catch (e) {
    if (e instanceof Wrong && e.line === undefined) e.line = line;
    throw e;
  }
}

const KINDS = { flowchart, graph: flowchart, sequenceDiagram: sequence, "stateDiagram-v2": states, erDiagram: entities };

/** What is wrong with a diagram, `null` when nothing is. `line` counts from 1 inside the diagram. */
export function check(code) {
  const lines = [];
  try {
    code.split(/\r?\n/).forEach((raw, i) => {
      const s = raw.trim();
      if (/^%%\{/.test(s) || (lines.length === 0 && s === "---")) at(i + 1, () => wrong("settings and themes are not allowed"));
      if (/[\t\u00a0\u200b]/.test(raw)) at(i + 1, () => wrong("a tabulator or an invisible sign"));
      if (s !== "" && !s.startsWith("%%")) lines.push([i + 1, s]);
    });
    if (lines.length === 0) wrong("the diagram is empty");
    const [[first, head], ...rest] = lines;
    const kind = KINDS[head.split(/\s/, 1)[0]];
    if (!kind) at(first, () => wrong(`"${head}" is no diagram this check knows (${Object.keys(KINDS).join(", ")})`));
    for (const [line, s] of rest) if (COLOURS.test(s)) at(line, () => wrong("own colours and styles fail in the dark theme"));
    at(first, () => kind(head, rest));
    return null;
  } catch (e) {
    if (!(e instanceof Wrong)) throw e;
    return { line: e.line ?? 1, message: e.message };
  }
}

/** The Mermaid blocks of a Markdown text: `line` is the one of the opening fence, `closed` whether it ends. */
export function blocks(text) {
  const out = [];
  let fence = null;
  text.split(/\r?\n/).forEach((raw, i) => {
    const m = /^\s*(?:>\s*)*(`{3,}|~{3,})\s*([^\s`]*)/.exec(raw);
    if (fence === null) {
      if (!m) return;
      fence = { mark: m[1], block: null };
      if (/^mermaid$/i.test(m[2])) {
        fence.block = { line: i + 1, code: [], closed: false };
        out.push(fence.block);
      }
    } else if (m && m[2] === "" && m[1][0] === fence.mark[0] && m[1].length >= fence.mark.length) {
      if (fence.block) fence.block.closed = true;
      fence = null;
    } else fence.block?.code.push(raw);
  });
  return out.map((b) => ({ ...b, code: b.code.join("\n") }));
}

function markdownFiles(path) {
  if (statSync(path).isFile()) return [path];
  return readdirSync(path, { withFileTypes: true })
    .filter((e) => e.name !== "node_modules" && !e.name.startsWith("."))
    .flatMap((e) => (e.isDirectory() ? markdownFiles(join(path, e.name)) : /\.(md|markdown)$/i.test(e.name) ? [join(path, e.name)] : []))
    .sort();
}

function main(args) {
  const root = resolve(fileURLToPath(new URL("..", import.meta.url)));
  let files;
  try {
    files = (args.length > 0 ? args.map((a) => resolve(a)) : [join(root, "docs")]).flatMap(markdownFiles);
  } catch (e) {
    console.error(`check-diagrams: ${e.message}`);
    return 2;
  }
  let seen = 0;
  let bad = 0;
  for (const file of files) {
    for (const b of blocks(readFileSync(file, "utf8"))) {
      seen++;
      const found = b.closed ? check(b.code) : { line: 0, message: "the block is never closed" };
      if (found === null) continue;
      bad++;
      console.error(`${relative(process.cwd(), file)}:${b.line + found.line}: ${found.message}`);
    }
  }
  console.log(`check-diagrams: ${seen} diagrams in ${files.length} files, ${bad} wrong`);
  // Nothing found means that nothing was checked.
  return bad > 0 || seen === 0 ? 1 : 0;
}

// Started as a program, also through a link; not when a test imports it.
if (process.argv[1] !== undefined && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  process.exitCode = main(process.argv.slice(2));
}
