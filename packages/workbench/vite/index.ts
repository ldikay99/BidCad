import tailwindcss from "@tailwindcss/vite";
import type { PluginOption } from "vite";
import { bidcadScope } from "./scopeCss.ts";

export { bidcadScope, SCOPE_CLASS, scopeSelector } from "./scopeCss.ts";

/**
 * Vite plugins that compile the workbench stylesheet: Tailwind (theme and utilities, no global reset)
 * followed by the scoping pass that confines every rule to `.bidcad-root`. Used by the library build,
 * the tests and the standalone shell.
 */
export function bidcadWorkbench(): PluginOption[] {
  return [
    tailwindcss(),
    {
      name: "bidcad:scope-css",
      config: () => ({ css: { postcss: { plugins: [bidcadScope()] } } }),
    },
  ];
}
