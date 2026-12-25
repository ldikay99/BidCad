// Tests of the check of the diagrams. Run: node --test scripts/check-diagrams.test.mjs
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { blocks, check } from "./check-diagrams.mjs";

const lines = (...all) => all.join("\n");

const good = {
  "flowchart": lines("flowchart TB", '  a["One<br/>two"] -->|"yes"| b{"Right?"}', '  subgraph s["Part"]', "    direction LR", '    c[("Store")]', "  end", "  b -.-> c", "  a <--> c"),
  "sequence": lines("sequenceDiagram", "  actor P as Person", "  participant S as Server", "  P->>S: go on", "  alt yes", "    S-->>P: done", "  else no", "    Note over P,S: nothing has changed", "  end"),
  "states": lines("stateDiagram-v2", '  state "Free" as Free', '  state "Held" as Held', "  [*] --> Free", "  Free --> Held: a tab writes", "  note right of Held", "    one at a time", "  end note"),
  "entities": lines("erDiagram", '  DRAWING ||--o{ VERSION : "has"'),
};

const bad = {
  "nothing in it": "",
  "a kind that is not known": lines("pie", '  "a" : 1'),
  "a node without a text": lines("flowchart TB", '  a["One"] --> b'),
  "a text without quotes": lines("flowchart TB", "  a[One (two)]"),
  "a bracket that is not closed": lines("flowchart TB", '  a["One"'),
  "a part that is not closed": lines("flowchart TB", '  subgraph s["Part"]', '  a["One"]'),
  "a word of the language as a name": lines("flowchart TB", '  end["One"]'),
  "a colour": lines("flowchart TB", '  a["One"]', "  style a fill:#fff"),
  "a text that begins like a list": lines("flowchart TB", '  a["1. One"]'),
  "a participant nobody announced": lines("sequenceDiagram", "  participant A as One", "  A->>B: hello"),
  "a message without a text": lines("sequenceDiagram", "  participant A as One", "  participant B as Two", "  A->>B:"),
  "a semicolon": lines("sequenceDiagram", "  participant A as One", "  participant B as Two", "  A->>B: one; two"),
  "an alternative that is not closed": lines("sequenceDiagram", "  participant A as One", "  participant B as Two", "  alt yes", "  A->>B: one"),
  "a state nobody named": lines("stateDiagram-v2", '  state "Free" as Free', "  Free --> Hled: a tab writes"),
};

for (const [what, code] of Object.entries(good)) {
  test(`accepts: ${what}`, () => assert.equal(check(code), null));
}

for (const [what, code] of Object.entries(bad)) {
  test(`refuses: ${what}`, () => {
    const found = check(code);
    assert.notEqual(found, null);
    assert.ok(found.message.length > 0);
  });
}

test("says in which line of the diagram the mistake is", () => {
  assert.equal(check(lines("flowchart TB", '  a["One"]', "  style a fill:#fff")).line, 3);
});

test("finds only Mermaid blocks in a document", () => {
  const text = lines("# Title", "```mermaid", "flowchart TB", "```", "```sh", "ls", "```");
  assert.equal(blocks(text).length, 1);
});

test("the program ends with 0, 1 or 2", () => {
  const folder = mkdtempSync(join(tmpdir(), "check-diagrams-"));
  const program = fileURLToPath(new URL("./check-diagrams.mjs", import.meta.url));
  const run = (path) => spawnSync(process.execPath, [program, path], { encoding: "utf8" }).status;
  const put = (code) => writeFileSync(join(folder, "a.md"), lines("```mermaid", code, "```", ""));
  try {
    put(good.flowchart);
    assert.equal(run(folder), 0);
    put(bad["a colour"]);
    assert.equal(run(folder), 1);
    writeFileSync(join(folder, "a.md"), "no diagram here\n");
    assert.equal(run(folder), 1);
    assert.equal(run(join(folder, "missing")), 2);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
});
