import { Tabs, TabsContent, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { iconOf, shortcutText, startsInteractively } from "../menus/model.ts";
import { useMenuText } from "../menus/useMenuText.ts";
import { useRunAction } from "../menus/useRunAction.ts";
import { ToolButton } from "./ToolButton.tsx";
import { TOOL_SETS, type ToolSetId } from "./toolsets.ts";

export interface ToolSetsProps {
  /** Called after a tool was started: a drawer or flyout holding the tool sets closes to show the canvas. */
  onPick?: (() => void) | undefined;
  /** The set shown first. */
  initial?: ToolSetId | undefined;
}

/**
 * The left panel: the tool sets (Draw, Modify, Annotate, Layers, Blocks, Properties, Utilities, View),
 * curated icon grids over the engine's registry. A tool starts its command; its tooltip shows the label,
 * the command id and the shortcut, and why it is disabled when it is.
 */
export function ToolSets({ onPick, initial = "draw" }: ToolSetsProps) {
  const { t } = useI18n();
  const text = useMenuText();
  return (
    <aside aria-label={t("Tool sets")} className="min-h-0 min-w-0 flex-1 overflow-auto bg-panel">
      <Tabs defaultValue={initial} orientation="horizontal">
        <TabsList aria-label={t("Tool set")} className="flex-wrap border-b border-panel-border">
          {TOOL_SETS.map((set) => (
            <TabsTrigger key={set.id} value={set.id}>
              {text(set.label)}
            </TabsTrigger>
          ))}
        </TabsList>
        {TOOL_SETS.map((set) => (
          <TabsContent key={set.id} value={set.id} className="p-3">
            <ToolGrid set={set.id} onPick={onPick} />
          </TabsContent>
        ))}
      </Tabs>
    </aside>
  );
}

/** The tools of one set as an icon grid; a short note until the engine's registry has arrived. */
export function ToolGrid({ set: id, onPick }: { set: ToolSetId; onPick?: (() => void) | undefined }) {
  const { t } = useI18n();
  const text = useMenuText();
  const run = useRunAction();
  const commands = useEngineState((s) => s.commands);
  const set = TOOL_SETS.find((s) => s.id === id);
  const byId = new Map(commands.map((c) => [c.id, c] as const));
  const tools = (set?.tools ?? []).flatMap((tool) => {
    const info = byId.get(tool.id);
    const icon = tool.icon ?? iconOf(tool.id);
    return info === undefined || icon === undefined ? [] : [{ info, icon }];
  });
  if (tools.length === 0) return <p className="text-text-dim">{t("Waiting for the drawing engine…")}</p>;
  return (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(max(2rem,var(--bc-control-height)),1fr))] gap-1">
      {tools.map(({ info, icon }) => (
        <ToolButton
          key={info.id}
          icon={icon}
          label={text(info.label)}
          commandId={info.id}
          shortcut={shortcutText(info)}
          enabled={info.enabled}
          reason={info.disabledReason}
          onRun={() => {
            run({ type: "command", id: info.id, interactive: startsInteractively(info) });
            onPick?.();
          }}
        />
      ))}
    </div>
  );
}
