import { IconButton, type IconName, Tabs, TabsContent, TabsList, TabsTrigger } from "@bidcad/ui-kit";
import { useI18n } from "../../i18n/index.ts";

interface Tool {
  icon: IconName;
  label: string;
}

interface ToolSet {
  id: string;
  label: string;
  tools: readonly Tool[];
}

/** Left panel with the tool sets. Tools stay disabled until the engine can run their commands. */
export function ToolSets() {
  const { t } = useI18n();
  const sets: readonly ToolSet[] = [
    {
      id: "draw",
      label: t("Draw"),
      tools: [
        { icon: "line", label: t("Line") },
        { icon: "polyline", label: t("Polyline") },
        { icon: "circle", label: t("Circle") },
        { icon: "arc", label: t("Arc") },
        { icon: "rectangle", label: t("Rectangle") },
      ],
    },
    {
      id: "modify",
      label: t("Modify"),
      tools: [
        { icon: "move", label: t("Move") },
        { icon: "copy-object", label: t("Copy") },
        { icon: "rotate", label: t("Rotate") },
        { icon: "trim", label: t("Trim") },
        { icon: "erase", label: t("Erase") },
      ],
    },
    { id: "annotate", label: t("Annotate"), tools: [] },
    { id: "layers", label: t("Layers"), tools: [{ icon: "layers", label: t("Layer manager") }] },
    { id: "blocks", label: t("Blocks"), tools: [] },
    {
      id: "properties",
      label: t("Properties"),
      tools: [{ icon: "properties", label: t("Properties palette") }],
    },
    { id: "utilities", label: t("Utilities"), tools: [] },
    { id: "view", label: t("View"), tools: [{ icon: "zoom-extents", label: t("Zoom extents") }] },
  ];
  return (
    <aside aria-label={t("Tool sets")} className="min-h-0 overflow-auto bg-panel">
      <Tabs defaultValue="draw" orientation="horizontal">
        <TabsList aria-label={t("Tool set")} className="flex-wrap border-b border-panel-border">
          {sets.map((set) => (
            <TabsTrigger key={set.id} value={set.id}>
              {set.label}
            </TabsTrigger>
          ))}
        </TabsList>
        {sets.map((set) => (
          <TabsContent key={set.id} value={set.id} className="p-3">
            {set.tools.length === 0 ? (
              <p className="text-text-dim">{t("No tools in this set yet")}</p>
            ) : (
              <div className="flex flex-wrap gap-1">
                {set.tools.map((tool) => (
                  <IconButton
                    key={tool.icon}
                    icon={tool.icon}
                    label={tool.label}
                    iconSize={24}
                    className="size-8"
                    disabled
                  />
                ))}
              </div>
            )}
          </TabsContent>
        ))}
      </Tabs>
    </aside>
  );
}
