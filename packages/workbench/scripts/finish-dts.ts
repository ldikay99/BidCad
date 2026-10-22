// Post-processes the declarations emitted by `tsc -p tsconfig.dts.json`:
//  - keeps only the files reachable from dist/index.d.ts (the public surface), so no declaration refers
//    to a workspace-only package;
//  - rewrites relative `.ts` / `.tsx` specifiers to `.js`, which is what the published layout resolves.
import { readdirSync, readFileSync, rmdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const dist = resolve(dirname(fileURLToPath(import.meta.url)), "..", "dist");
const SPECIFIER = /(from\s+|import\s*\(\s*|import\s+)(["'])(\.{1,2}\/[^"']+?)\.(?:tsx?|js)\2/g;

function listDeclarations(dir: string, found: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) listDeclarations(path, found);
    else if (entry.name.endsWith(".d.ts")) found.push(path);
  }
  return found;
}

const reachable = new Set<string>();
const queue = [join(dist, "index.d.ts")];
while (queue.length > 0) {
  const file = queue.pop();
  if (file === undefined || reachable.has(file)) continue;
  reachable.add(file);
  const text = readFileSync(file, "utf8");
  for (const match of text.matchAll(SPECIFIER)) {
    const target = resolve(dirname(file), `${match[3]}.d.ts`);
    queue.push(target);
  }
}

for (const file of listDeclarations(dist)) {
  if (!reachable.has(file)) {
    rmSync(file);
    continue;
  }
  const text = readFileSync(file, "utf8");
  writeFileSync(file, text.replace(SPECIFIER, "$1$2$3.js$2"));
}

/** Removes directories left empty by the pruning above. */
function pruneEmpty(dir: string): void {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.isDirectory()) pruneEmpty(join(dir, entry.name));
  }
  if (dir !== dist && readdirSync(dir).length === 0) rmdirSync(dir);
}
pruneEmpty(dist);
process.stdout.write(`declarations: ${reachable.size} files (${relative(process.cwd(), dist)})\n`);
