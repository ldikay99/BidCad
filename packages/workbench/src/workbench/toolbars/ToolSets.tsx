import { Tabs, TabsContent, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { iconOf, shortcutText, startsInteractively } from "../menus/model.ts";
import { useMenuText } from "../menus/useMenuText.ts";
import { useRunAction } from "../menus/useRunAction.ts";
import { ToolButton } from "./ToolButton.tsx";
import { TOOL_SETS } from "./toolsets.ts";

/**
 * The left panel: the tool sets (Draw, Modify, Annotate, Layers, Blocks, Properties, Utilities, View),
 * curated icon grids over the engine's registry. A tool starts its command; its tooltip shows the label,
 * the command id and the shortcut, and why it is disabled when it is.
 */
export function ToolSets() {
  const { t } = useI18n();
  const text = useMenuText();
  const run = useRunAction();
  const commands = useEngineState((s) => s.commands);
  const byId = new Map(commands.map((c) => [c.id, c] as const));
  return (
    <aside aria-label={t("Tool sets")} className="min-h-0 overflow-auto bg-panel">
      <Tabs defaultValue="draw" orientation="horizontal">
        <TabsList aria-label={t("Tool set")} className="flex-wrap border-b border-panel-border">
          {TOOL_SETS.map((set) => (
            <TabsTrigger key={set.id} value={set.id}>
              {text(set.label)}
            </TabsTrigger>
          ))}
        </TabsList>
        {TOOL_SETS.map((set) => {
          const tools = set.tools.flatMap((tool) => {
            const info = byId.get(tool.id);
            const icon = tool.icon ?? iconOf(tool.id);
            return info === undefined || icon === undefined ? [] : [{ info, icon }];
          });
          return (
            <TabsContent key={set.id} value={set.id} className="p-3">
              {tools.length === 0 ? (
                <p className="text-text-dim">{t("Waiting for the drawing engine…")}</p>
              ) : (
                <div className="grid grid-cols-[repeat(auto-fill,minmax(2rem,1fr))] gap-1">
                  {tools.map(({ info, icon }) => (
                    <ToolButton
                      key={info.id}
                      icon={icon}
                      label={text(info.label)}
                      commandId={info.id}
                      shortcut={shortcutText(info)}
                      enabled={info.enabled}
                      reason={info.disabledReason}
                      onRun={() =>
                        run({ type: "command", id: info.id, interactive: startsInteractively(info) })
                      }
                    />
                  ))}
                </div>
              )}
            </TabsContent>
          );
        })}
      </Tabs>
    </aside>
  );
}
