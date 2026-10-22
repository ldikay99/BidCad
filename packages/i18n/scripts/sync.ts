// Regenerates the files derived from the source: catalogs/en.json (identity) and src/keys.gen.ts.
// Usage: pnpm --filter @bidcad/i18n sync
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { englishCatalog, renderKeys } from "./render.ts";
import { CATALOG_DIR, KEYS_FILE, scanSources } from "./scan.ts";

const result = scanSources();
if (result.errors.length > 0) {
  process.stderr.write(`${result.errors.join("\n")}\n`);
  process.exit(1);
}
const english = englishCatalog(result.messages, result.plurals);
writeFileSync(join(CATALOG_DIR, "en.json"), `${JSON.stringify(english, null, 2)}\n`);
writeFileSync(KEYS_FILE, renderKeys(result.messages, result.plurals));
process.stdout.write(`${result.messages.length} messages, ${result.plurals.length} plurals\n`);
